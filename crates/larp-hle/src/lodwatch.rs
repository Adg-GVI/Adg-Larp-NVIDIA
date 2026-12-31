//! C3HUNT: observe the title's distance calculation for the bank's authored L (and any other object with
//! the same L). This identifies scalar inputs, not an object. A separate dev A/B can change the
//! registered radius for just one known sibling group. See docs/topics/lmb-ports.md "Far windows at night".

use std::sync::atomic::{
    AtomicBool, AtomicU8, AtomicU64, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};

mod scratch;

const AT: usize = 0x04F2_E350;
// vmovss xmm0,[rip+disp32], the title's 1.0.
const FIRST: &[u8] = &[0xc5, 0xfa, 0x10, 0x05, 0x80, 0x8b, 0x09, 0x01];
const L: f32 = 1098.0;
static OWN: AtomicUsize = AtomicUsize::new(0);
static RADIUS: AtomicUsize = AtomicUsize::new(0);
static TRIAL: AtomicBool = AtomicBool::new(false);
// c3hunt70: the nine siblings share the second far model's origin and the title's exact
// radius. This is a dev reproduction key, not a way to identify lit buildings in general.
const PARENT: Entity = Entity {
    at: [-1095.8918, -1285.4294, 87.81824],
    kind: 1,
    distance: 2172,
    group: 0x53,
};
const STOCK: f32 = 337.86072;
// At effective scale .4, R + .4(L - R) becomes R + .5(L - R) when R grows by
// (L - R)/6. This also affects other scales below 1. The title still controls the fade.
const EXTENDED: f32 = STOCK + (L - STOCK) / 6.0;
static CANDIDATES: AtomicU64 = AtomicU64::new(0);
static UNREADABLE: AtomicU64 = AtomicU64::new(0);
static OTHER: AtomicU64 = AtomicU64::new(0);
static MATCHED: AtomicU64 = AtomicU64::new(0);
static CHANGED: AtomicU64 = AtomicU64::new(0);

// FUN_140068c00 registers the entity in the culling arrays. FUN_1451f90d0 also asks for
// the same radius. Both pass the entity in RCX and take the result from XMM0.
type Radius = unsafe extern "C" fn(*const u8) -> f32;

#[derive(Debug, PartialEq)]
struct Entity {
    at: [f32; 3],
    kind: u8,
    distance: u16,
    group: u16,
}

// Use a checked copy for the optional parent, which is not necessarily a simple building.
// Never keep entity pointers after the call or follow a chain of parents.
fn entity(address: usize) -> Option<Entity> {
    use windows_sys::Win32::System::{
        Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess,
    };
    let mut bytes = [0u8; 0x98];
    let mut n = 0;
    // SAFETY: the OS checks the source range and copies at most bytes.len() into this stack buffer.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const _,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            &mut n,
        )
    };
    if ok == 0 || n != bytes.len() {
        return None;
    }
    let short = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let float = |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let x = float(0x70) + f32::from(short(0x7c) as i16) * 32.0;
    let y = float(0x74) + f32::from(short(0x7e) as i16) * 32.0;
    Some(Entity {
        at: [x, y, float(0x78)],
        kind: bytes[0x30],
        distance: short(0x88),
        group: short(0x96),
    })
}

#[derive(Debug, PartialEq)]
struct Group {
    child: Entity,
    parent: Option<Entity>,
    radius: f32,
    returned: f32,
    frame: u64,
}

fn target(child: &Entity, parent: Option<&Entity>, radius: f32) -> bool {
    child.kind == 1
        && child.group == 0x52
        && child.distance == L as u16
        && parent == Some(&PARENT)
        && radius == STOCK
}

static GROUPS: [std::sync::OnceLock<Group>; 64] = [const { std::sync::OnceLock::new() }; 64];
static NEXT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn radius(thing: *const u8) -> f32 {
    // SAFETY: the detour publishes the trampoline before installing this hook.
    let answer = unsafe { std::mem::transmute::<usize, Radius>(RADIUS.load(Relaxed))(thing) };
    // SAFETY: both callers use the live entity's +88 distance. Only read the parent address
    // at +80 for the same kind that the title's radius code does (not kinds 9/10).
    unsafe {
        if !thing.is_null()
            && thing.add(0x30).read() == 1
            && thing.add(0x88).cast::<u16>().read_unaligned() == L as u16
        {
            CANDIDATES.fetch_add(1, Relaxed);
            let Some(child) = entity(thing as usize) else {
                UNREADABLE.fetch_add(1, Relaxed);
                return answer;
            };
            let ptr = thing.add(0x80).cast::<usize>().read_unaligned();
            let parent = if ptr == 0 { None } else { entity(ptr) };
            let mut returned = answer;
            if ptr != 0 && parent.is_none() {
                UNREADABLE.fetch_add(1, Relaxed);
            } else if target(&child, parent.as_ref(), answer) {
                MATCHED.fetch_add(1, Relaxed);
                if TRIAL.load(Relaxed) {
                    returned = EXTENDED;
                    CHANGED.fetch_add(1, Relaxed);
                }
            } else {
                OTHER.fetch_add(1, Relaxed);
            }
            // Only the report is deduplicated. Every call, including re-registration,
            // sees the same policy even when the observation table is full.
            if !GROUPS.iter().any(|slot| {
                slot.get()
                    .is_some_and(|g| g.child == child && g.parent == parent && g.radius == answer)
            }) {
                let index = NEXT.fetch_add(1, Relaxed);
                if let Some(slot) = GROUPS.get(index) {
                    let _ = slot.set(Group {
                        child,
                        parent,
                        radius: answer,
                        returned,
                        frame: crate::frame::current(),
                    });
                }
            }
            return returned;
        }
    }
    answer
}

// Keep distinct, exact inputs and answers. Each slot is published once. Racing initial insertions can
// split one signature over two rows, never double count a call. No blocking on cull workers.
struct Row {
    state: AtomicU8,
    object: AtomicU64,
    scales: AtomicU64,
    answer: AtomicU64,
    calls: AtomicU64,
}

impl Row {
    const fn new() -> Self {
        Self {
            state: AtomicU8::new(0),
            object: AtomicU64::new(0),
            scales: AtomicU64::new(0),
            answer: AtomicU64::new(0),
            calls: AtomicU64::new(0),
        }
    }

    fn add(&self, object: u64, scales: u64, answer: u32) -> bool {
        match self.state.load(Acquire) {
            0 if self.state.compare_exchange(0, 1, Relaxed, Relaxed).is_ok() => {
                self.object.store(object, Relaxed);
                self.scales.store(scales, Relaxed);
                self.answer.store(u64::from(answer), Relaxed);
                self.state.store(2, Release);
            }
            2 if self.object.load(Relaxed) == object
                && self.scales.load(Relaxed) == scales
                && self.answer.load(Relaxed) == u64::from(answer) => {}
            _ => return false,
        }
        self.calls.fetch_add(1, Relaxed);
        true
    }
}

static ROWS: [Row; 256] = [const { Row::new() }; 256];
static LOST: AtomicU64 = AtomicU64::new(0);

// Scalar corroboration only. The first member's exact geometry in the selected
// dictionary. A call with these inputs need not belong to its particular instance.
static PAIR: [AtomicU64; 2] = [const { AtomicU64::new(u64::MAX) }; 2];

fn geometry(l: f32, radius: f32) -> u64 {
    (u64::from(l.to_bits()) << 32) | u64::from(radius.to_bits())
}

fn observe_geometry(l: f32, r: f32, extended: f32) {
    PAIR[0].store(geometry(l, r), Relaxed);
    PAIR[1].store(geometry(l, extended), Relaxed);
}

fn line() {
    static PRINTED: AtomicUsize = AtomicUsize::new(0);
    for (i, slot) in GROUPS.iter().enumerate().skip(PRINTED.load(Relaxed)) {
        let Some(group) = slot.get() else { break };
        tracing::info!("C3HUNT LOD registration {group:?}");
        PRINTED.store(i + 1, Relaxed);
    }
    let trial = TRIAL.load(Relaxed);
    let candidates = CANDIDATES.load(Relaxed);
    let unreadable = UNREADABLE.load(Relaxed);
    let other = OTHER.load(Relaxed);
    let matched = MATCHED.load(Relaxed);
    let changed = CHANGED.load(Relaxed);
    let balanced =
        candidates == unreadable + other + matched && changed == if trial { matched } else { 0 };
    let siblings = GROUPS
        .iter()
        .enumerate()
        .filter(|(i, slot)| {
            slot.get().is_some_and(|g| {
                target(&g.child, g.parent.as_ref(), g.radius)
                    && !GROUPS[..*i].iter().any(|s| {
                        s.get()
                            .is_some_and(|prev| prev.child == g.child && prev.parent == g.parent)
                    })
            })
        })
        .count();
    tracing::info!(
        "C3HUNT LOD group trial={trial} candidates={candidates} unreadable={unreadable} other={other} matched={matched} changed={changed} balanced={balanced} siblings={siblings}"
    );
    let mut total = 0;
    let mut rows = 0;
    let mut shown = 0;
    let mut stock = 0;
    let mut extended = 0;
    let mut unexpected = 0;
    for row in &ROWS {
        if row.state.load(Acquire) != 2 {
            continue;
        }
        let n = row.calls.swap(0, Relaxed);
        if n == 0 {
            continue;
        }
        total += n;
        rows += 1;
        let object = row.object.load(Relaxed);
        let scales = row.scales.load(Relaxed);
        let radius = f32::from_bits(object as u32);
        let kind = (object >> 32) as u8;
        let flags = (object >> 40) as u8;
        let length = (object >> 48) as u16;
        let selected = f32::from_bits(scales as u32);
        let multiplier = f32::from_bits((scales >> 32) as u32);
        let result = f32::from_bits(row.answer.load(Relaxed) as u32);
        if length == L as u16 && kind == 1 && flags == 0x80 && (radius == STOCK || radius == EXTENDED) {
            if radius == STOCK {
                stock += n;
            } else {
                extended += n;
            }
            let s = selected * multiplier;
            let predicted = if s < 1.0 {
                s.mul_add(L - radius, radius)
            } else {
                s * L
            };
            // After a dictionary has been verified, its radius can change within
            // one reporting window. Report both counts for the live comparison.
            if predicted != result || (!scratch::ready() && trial != (radius == EXTENDED)) {
                unexpected += n;
            }
        }
        if rows > 24 {
            continue;
        }
        tracing::info!(
            "C3HUNT LOD L={length} R={radius} kind={kind} flags={flags:#04x} selected={selected} multiplier={multiplier} result={result} n={n}"
        );
        shown += n;
    }
    let dropped = LOST.swap(0, Relaxed);
    let overflow = NEXT.load(Relaxed).saturating_sub(GROUPS.len());
    tracing::info!(
        "C3HUNT LOD frame={} rows={rows} shown={shown} hidden={} dropped={dropped} total={} registration_overflow={overflow} stock={stock} extended={extended} unexpected={unexpected}",
        crate::frame::current(),
        total - shown,
        total + dropped
    );
}

// FUN_144f2e350: ECX, DL, R8B, R9B, then 5 low bytes on the stack, then 11 floats
// in eight-byte slots at rsp+50h through rsp+a0h. VBLENDVPS returns a scalar in XMM0.
type Distance = unsafe extern "C" fn(
    u32,
    u8,
    u8,
    u8,
    u8,
    u8,
    u8,
    u8,
    u8,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
) -> f32;

unsafe extern "C" fn watch(
    kind: u32,
    a: u8,
    b: u8,
    c: u8,
    d: u8,
    e: u8,
    f: u8,
    g: u8,
    h: u8,
    l: f32,
    r: f32,
    p12: f32,
    p13: f32,
    p14: f32,
    p15: f32,
    p16: f32,
    p17: f32,
    p18: f32,
    p19: f32,
    p20: f32,
) -> f32 {
    // SAFETY: the detour publishes the trampoline before installing this hook, same ABI.
    let original = unsafe { std::mem::transmute::<usize, Distance>(OWN.load(Relaxed)) };
    // SAFETY: all arguments are forwarded unchanged, including the original category flags.
    let answer = unsafe {
        original(
            kind, a, b, c, d, e, f, g, h, l, r, p12, p13, p14, p15, p16, p17, p18, p19, p20,
        )
    };
    if l == L || PAIR.iter().any(|pair| pair.load(Relaxed) == geometry(l, r)) {
        let mut flags = u8::from(a != 0);
        let mut selected = if kind == 13 && a == 0 { p12 } else { 1.0 };
        for (i, (on, scale)) in [
            (b, p16),
            (c, p17),
            (d, p13),
            (e, p14),
            (f, p15),
            (g, p18),
            (h, p19),
        ]
        .into_iter()
        .enumerate()
        {
            if on != 0 {
                flags |= 2 << i;
                selected = scale;
            }
        }
        let object = u64::from(r.to_bits()) | (u64::from(kind) << 32) | (u64::from(flags) << 40) | (u64::from(l as u16) << 48);
        let scales = u64::from(selected.to_bits()) | (u64::from(p20.to_bits()) << 32);
        if !ROWS
            .iter()
            .any(|row| row.add(object, scales, answer.to_bits()))
        {
            LOST.fetch_add(1, Relaxed);
        }
    }
    answer
}

/// # Safety
/// The mapped title image has this hash and no title code runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    let auto = std::env::var("LARP_LOD_AUTO").ok();
    let watch = std::env::var("LARP_LOD_WATCH").as_deref() == Ok("1");
    if auto.as_deref() == Some("1") || (!watch && auto.is_none()) {
        // SAFETY: checked image. The room path owns the pack hook exclusively.
        // AUTO=1 preserves the opt-in experiment. AUTO=0 leaves all hooks out.
        unsafe { crate::windowlod::install(hash, base, auto.is_some()) };
        return;
    }
    if !watch || larp_game::hooks::hooks(hash).is_none() {
        return;
    }
    // SAFETY: verified title build, one complete RIP-relative load, and the signature above.
    match unsafe { larp_loader::detour(base + AT, FIRST, &[4], self::watch as Distance as usize, &OWN) } {
        Ok(()) => {
            larp_gpu::threadset::each_step(line);
            // SAFETY: same checked image, before any title code.
            unsafe { scratch::install(base) };
            tracing::info!("C3HUNT LOD watching {AT:#x} L={L}");
            // push rsi, rdi, rbx; sub rsp,60h.
            let first = &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x60];
            TRIAL.store(
                std::env::var("LARP_LOD_GROUP").as_deref() == Ok("1"),
                Relaxed,
            );
            // SAFETY: same checked image, complete instructions with no relative operands.
            match unsafe {
                larp_loader::detour(
                    base + 0x051F_9740,
                    first,
                    &[],
                    radius as Radius as usize,
                    &RADIUS,
                )
            } {
                Ok(()) => tracing::info!("C3HUNT LOD watching registration"),
                Err(e) => tracing::warn!("C3HUNT LOD registration unavailable: {e}"),
            }
        }
        Err(e) => tracing::warn!("C3HUNT LOD unable to watch {AT:#x}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lodwatch_trial_checks_the_whole_parent_and_sibling_class() {
        let mut child = Entity {
            kind: 1,
            group: 0x52,
            distance: 1098,
            at: [-1073.8282, -1475.3699, 47.201508],
        };
        assert!(target(&child, Some(&PARENT), STOCK));
        child.at = [-1235.97, -1424.35, 76.8502];
        assert!(target(&child, Some(&PARENT), STOCK));
        assert!(!target(&child, None, STOCK));
        assert!(!target(&child, Some(&PARENT), STOCK + 0.001));
        let mut other = PARENT;
        other.at[1] += 1.0;
        assert!(!target(&child, Some(&other), STOCK));
        other = PARENT;
        other.group = 0x52;
        assert!(!target(&child, Some(&other), STOCK));
        child.group = 0x51;
        assert!(!target(&child, Some(&PARENT), STOCK));
        assert!((0.4f32.mul_add(L - EXTENDED, EXTENDED) - (L + STOCK) / 2.0).abs() < 0.001);
    }

    #[test]
    fn lodwatch_radius_records_child_and_parent_and_only_extends_on_request() {
        unsafe extern "C" fn fixture(_: *const u8) -> f32 {
            STOCK
        }
        let mut parent = [0u8; 0x98];
        parent[0x88..0x8a].copy_from_slice(&2172u16.to_le_bytes());
        let mut child = [0u8; 0x98];
        child[0x30] = 1;
        child[0x7c..0x7e].copy_from_slice(&(-33i16).to_le_bytes());
        child[0x80..0x88].copy_from_slice(&(parent.as_ptr() as usize).to_le_bytes());
        child[0x88..0x8a].copy_from_slice(&(L as u16).to_le_bytes());
        RADIUS.store(fixture as Radius as usize, Relaxed);
        for _ in 0..2 {
            // SAFETY: the fixture is installed and both records are live.
            assert_eq!(unsafe { radius(child.as_ptr()) }, STOCK);
        }
        assert_eq!(NEXT.load(Relaxed), 1);
        let group = GROUPS[0].get().expect("registration");
        assert_eq!(group.child.at, [-1056.0, 0.0, 0.0]);
        assert_eq!(group.parent.as_ref().map(|p| p.distance), Some(2172));
        parent[0x30] = 1;
        parent[0x96..0x98].copy_from_slice(&PARENT.group.to_le_bytes());
        for (i, f) in PARENT.at.into_iter().enumerate() {
            parent[0x70 + i * 4..0x74 + i * 4].copy_from_slice(&f.to_le_bytes());
        }
        child[0x96..0x98].copy_from_slice(&0x52u16.to_le_bytes());
        // SAFETY: same live fixture and records.
        assert_eq!(unsafe { radius(child.as_ptr()) }, STOCK);
        TRIAL.store(true, Relaxed);
        // SAFETY: same live fixture and records, with a matching parent.
        assert_eq!(unsafe { radius(child.as_ptr()) }, EXTENDED);
        child[0x96] = 0x51;
        // SAFETY: same live fixture and records, now in a different group.
        assert_eq!(unsafe { radius(child.as_ptr()) }, STOCK);
        TRIAL.store(false, Relaxed);
        assert_eq!(CANDIDATES.load(Relaxed), 5);
        assert_eq!(OTHER.load(Relaxed), 3);
        assert_eq!(MATCHED.load(Relaxed), 2);
        assert_eq!(CHANGED.load(Relaxed), 1);
        std::hint::black_box(&child);
        std::hint::black_box(parent);
    }

    #[test]
    fn lodwatch_passes_every_argument_and_returns_xmm0() {
        #[inline(never)]
        unsafe extern "C" fn fixture(
            k: u32,
            a: u8,
            b: u8,
            c: u8,
            d: u8,
            e: u8,
            f: u8,
            g: u8,
            h: u8,
            l: f32,
            r: f32,
            i: f32,
            j: f32,
            m: f32,
            n: f32,
            o: f32,
            p: f32,
            q: f32,
            s: f32,
            t: f32,
        ) -> f32 {
            if k == 13
                && [a, b, c, d, e, f, g, h] == [0, 2, 3, 4, 5, 6, 7, 8]
                && r == 337.125
                && [i, j, m, n, o, p, q, s, t] == [12., 13., 14., 15., 16., 17., 18., 19., 0.4]
            {
                l - 0.125
            } else {
                -1.0
            }
        }
        OWN.store(fixture as Distance as usize, Relaxed);
        let hook: Distance = watch;
        for l in [L, 72.0] {
            // SAFETY: the original is the fixture above, with the same signature.
            let result = unsafe {
                hook(
                    13, 0, 2, 3, 4, 5, 6, 7, 8, l, 337.125, 12., 13., 14., 15., 16., 17., 18., 19.,
                    0.4,
                )
            };
            assert_eq!(result, l - 0.125);
        }
        assert_eq!(ROWS[0].calls.load(Relaxed), 1);
        assert_eq!(ROWS[0].scales.load(Relaxed) as u32, 19.0f32.to_bits());
    }
}
