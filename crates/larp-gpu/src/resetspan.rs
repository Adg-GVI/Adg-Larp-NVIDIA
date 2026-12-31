//! C3HUNT: relate actual present gaps to the render token containing the size callback
//! and the next three. Texture work can overlap on multiple threads. Only the union of
//! the clipped intervals is elapsed time. Phase totals are thread time, by completion.
pub use crate::resetwarm::local_quality;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::thread::ThreadId;
use std::time::Instant;
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

static ACTIVE: AtomicU64 = AtomicU64::new(0);
static WINDOW: Mutex<Option<Window>> = Mutex::new(None);

struct Window {
    epoch: u64,
    render: ThreadId,
    token: u64,
    base: Instant,
    armed: Instant,
    ends: Vec<Instant>,
    presents: Vec<(u64, Instant, Instant)>,
    textures: Vec<Texture>,
    starts: usize,
    overflow: bool,
}

/// Called once at the output size callback on the render thread.
pub fn sizes(token: u64, base: Instant) {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var("LARP_RESET_SPAN").is_ok_and(|s| s == "1")) {
        return;
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let epoch = NEXT.fetch_add(1, Relaxed);
    let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    if window.is_some() {
        tracing::warn!("C3HUNT reset span: previous observation interrupted");
    }
    *window = Some(Window {
        epoch,
        render: std::thread::current().id(),
        token,
        base,
        armed: Instant::now(),
        ends: Vec::new(),
        presents: Vec::new(),
        textures: Vec::new(),
        starts: 0,
        overflow: false,
    });
    ACTIVE.store(epoch, Relaxed);
    drop(window);
    crate::resetwarm::sizes(epoch);
}

/// True for the following render intervals, so their render waits can be correlated.
pub fn token(now: Instant) -> bool {
    if ACTIVE.load(Relaxed) == 0 {
        return false;
    }
    let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    let Some(w) = window.as_mut() else {
        return false;
    };
    if w.render != std::thread::current().id() {
        return false;
    }
    let adjacent = !w.ends.is_empty();
    w.ends.push(now);
    if w.ends.len() <= 2 {
        crate::resetwarm::token(adjacent);
    }
    // Let a racing completion cross one or more token boundaries without waiting
    // on a recording thread. Reject an incomplete observation after eight.
    if w.ends.len() == 8 || (w.ends.len() >= 4 && w.starts == w.textures.len()) {
        ACTIVE.store(0, Relaxed);
        let w = window.take().unwrap();
        drop(window);
        w.report();
    }
    adjacent
}

/// Same two clocks as sixty::present, also when the previous present predates arm.
pub(crate) fn present(before: Instant, now: Instant) {
    if ACTIVE.load(Relaxed) == 0 {
        return;
    }
    if let Some(w) = WINDOW.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        if w.presents.len() < 64 {
            w.presents.push((crate::queue::presented(), before, now));
        } else {
            w.overflow = true;
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Phase {
    Pool,
    Placed,
    Committed,
    Stream,
    Query,
}

pub(crate) struct Clock {
    twin: Option<bool>,
    start: Instant,
    pub(crate) epoch: u64,
    phase: Cell<[u64; 5]>,
    resource: Cell<Option<u64>>,
    committed: Cell<Option<Shape>>,
}

pub(crate) fn texture() -> Option<Clock> {
    let epoch = ACTIVE.load(Relaxed);
    if epoch == 0 {
        return None;
    }
    let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    let w = window.as_mut().filter(|w| w.epoch == epoch)?;
    if w.starts == 16384 {
        w.overflow = true;
        return None;
    }
    w.starts += 1;
    Some(Clock {
        twin: None,
        start: Instant::now(),
        epoch,
        phase: Cell::new([0; 5]),
        resource: Cell::new(None),
        committed: Cell::new(None),
    })
}

impl Clock {
    /// Legacy CreateCommittedResource for the colour or extra depth
    /// plane twin. Neither call is part of host_texture.
    pub(crate) fn twin(mut self, plane:bool, texture:Option<&ID3D12Resource>) {
        self.twin=Some(plane);
        let mut phases=[0;5];
        phases[Phase::Committed as usize]=self.start.elapsed().as_nanos() as u64;
        self.phase.set(phases);
        if let Some(t)=texture {
            self.made(t, Some((8,false,false,false))); // legacy UAV state
        }
    }

    pub(crate) fn phase(&self, phase: Phase) -> Mark<'_> {
        Mark(self, phase, Instant::now())
    }

    // Only the final committed branch supplies creation options. No title
    // pointers or resource references survive this call.
    pub(crate) fn made(
        &self,
        resource: &ID3D12Resource,
        committed: Option<(u32, bool, bool, bool)>,
    ) -> u64 {
        let _query = self.phase(Phase::Query);
        use windows::Win32::Graphics::Direct3D12::{
            D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_TEXTURE_LAYOUT_UNKNOWN,
        };
        // SAFETY: this is the live resource just created by this host device.
        let bytes = crate::host::host().map_or(u64::MAX, |host| unsafe {
            let d = resource.GetDesc();
            let allocation = host.device.GetResourceAllocationInfo(0, &[d]);
            if let Some((state, cast, clear, addressed)) = committed {
                self.committed.set(Some(Shape {
                    width: d.Width,
                    height: d.Height,
                    format: d.Format.0 as u32,
                    layers: d.DepthOrArraySize,
                    mips: d.MipLevels,
                    flags: d.Flags.0 as u32,
                    simple: d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
                        && d.Layout == D3D12_TEXTURE_LAYOUT_UNKNOWN
                        && d.SampleDesc.Count == 1
                        && d.SampleDesc.Quality == 0,
                    state,
                    cast,
                    clear,
                    addressed,
                    bytes: allocation.SizeInBytes,
                    alignment: allocation.Alignment,
                }));
            }
            allocation.SizeInBytes
        });
        self.resource.set(Some(bytes));
        bytes
    }
}

pub(crate) struct Mark<'a>(&'a Clock, Phase, Instant);

impl Drop for Mark<'_> {
    fn drop(&mut self) {
        let mut phases = self.0.phase.get();
        phases[self.1 as usize] += self.2.elapsed().as_nanos() as u64;
        self.0.phase.set(phases);
    }
}

struct Texture {
    twin: Option<bool>,
    start: Instant,
    end: Instant,
    render: bool,
    phase: [u64; 5],
    bytes: Option<u64>,
    committed: Option<Shape>,
}

impl Drop for Clock {
    fn drop(&mut self) {
        let end = Instant::now();
        let mut window = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = window.as_mut().filter(|w| w.epoch == self.epoch) {
            w.textures.push(Texture {
                twin:self.twin,
                start: self.start,
                end,
                render: std::thread::current().id() == w.render,
                phase: self.phase.get(),
                bytes: self.resource.get(),
                committed: self.committed.get(),
            });
        }
    }
}

fn ns(a: Instant, b: Instant) -> u64 {
    (b - a).as_nanos() as u64
}

/// Input sorted by start. Track uncovered time independently, including both ends.
fn coverage(textures: &[Texture], a: Instant, b: Instant) -> Option<(u64, u64)> {
    coverage_of(textures,a,b,|t|t.twin.is_none())
}

fn coverage_of(textures: &[Texture], a: Instant, b: Instant, include:impl Fn(&Texture)->bool) -> Option<(u64,u64)> {
    let mut through = a;
    let (mut busy, mut gap) = (0, 0);
    for t in textures {
        if !include(t) {continue;}
        let start = t.start.max(a);
        let end = t.end.min(b);
        if end <= through || start >= end {
            continue;
        }
        gap += ns(through, through.max(start));
        busy += ns(through.max(start), end);
        through = end;
    }
    gap += ns(through, b);
    (busy + gap == ns(a, b)).then_some((busy, gap))
}

#[derive(Default, Debug)]
struct Totals {
    count: u64,
    made: u64,
    bytes: u64,
    failed: u64,
    total_ns: u64,
    phases: [u64; 5],
    other_ns: u64,
}

impl Totals {
    fn add(&mut self, t: &Texture) -> Option<()> {
        self.count += 1;
        match t.bytes {
            Some(u64::MAX) => return None,
            Some(bytes) => {
                self.made += 1;
                self.bytes += bytes;
            }
            None => self.failed += 1,
        }
        let elapsed = ns(t.start, t.end);
        self.total_ns += elapsed;
        self.other_ns += elapsed.checked_sub(t.phase.iter().sum())?;
        for (sum, p) in self.phases.iter_mut().zip(t.phase) {
            *sum += p;
        }
        (self.made + self.failed == self.count
            && self.phases.iter().sum::<u64>() + self.other_ns == self.total_ns)
            .then_some(())
    }
}

impl Window {
    fn report(mut self) {
        self.textures.sort_unstable_by_key(|t| t.start);
        if self.checked().is_none() {
            tracing::warn!(
                token = self.token,
                starts = self.starts,
                completed = self.textures.len(),
                overflow = self.overflow,
                presents = self.presents.len(),
                "C3HUNT reset span: split unavailable"
            );
        }
    }

    fn checked(&self) -> Option<()> {
        if self.overflow
            || self.starts != self.textures.len()
            || self.base > self.armed
            || self.presents.is_empty()
            || self.ends.first()? < &self.armed
            || !self.ends.is_sorted()
        {
            return None;
        }
        let mut from = self.base;
        let mut sums = Vec::new();
        let mut completed = 0;
        for &end in &self.ends {
            let mut roles = [Totals::default(), Totals::default()];
            let mut twins = Twins::default();
            for t in &self.textures {
                if t.start < self.armed || t.start > t.end {
                    return None;
                }
                if t.end >= from && t.end < end {
                    if let Some(plane)=t.twin { twins.add(t,plane)?; }
                    else { roles[usize::from(!t.render)].add(t)?; }
                    completed += 1;
                }
            }
            let (busy, gap) = coverage(&self.textures, from, end)?;
            let mut classes = Classes::default();
            for t in self
                .textures
                .iter()
                .filter(|t| t.twin.is_none() && t.end >= from && t.end < end)
            {
                classes.add(t)?;
            }
            classes.check(&roles)?;
            twins.check(&self.textures,from,end,busy)?;
            sums.push((from, end, busy, gap, roles, classes, twins));
            from = end;
        }
        if completed != self.starts {
            return None;
        }
        for &(frame, a, b) in &self.presents {
            if a > b {
                return None;
            }
            let (busy, _) = coverage(&self.textures, a, b)?;
            let (combined, _) = coverage_of(&self.textures,a,b,|_|true)?;
            let before_arm = ns(a, self.armed.clamp(a, b));
            let covered = ns(self.armed.clamp(a, b), b);
            if before_arm + covered != ns(a, b) || busy > combined || combined > covered {
                return None;
            }
            tracing::info!(
                token = self.token,
                frame,
                start_us = signed_us(self.base, a),
                end_us = signed_us(self.base, b),
                elapsed_us = ns(a, b) / 1000,
                before_arm_us = before_arm / 1000,
                texture_union_us = busy / 1000,
                observed_other_us = (covered - busy) / 1000,
                including_twins_us=combined/1000, twin_increment_us=(combined-busy)/1000,
                "C3HUNT reset span: present check=ok"
            );
        }
        for (i, (a, b, busy, gap, roles, classes,twins)) in sums.iter().enumerate() {
            tracing::info!(token = self.token, offset = i, arm_us = ns(self.base,self.armed)/1000,
                start_us = ns(self.base,*a)/1000, end_us = ns(self.base,*b)/1000, elapsed_us = ns(*a,*b)/1000,
                texture_union_us = busy/1000, rest_us = gap/1000, render = ?roles[0], others = ?roles[1],
                "C3HUNT reset span: token check=ok phases_ns=[pool,placed,committed,stream,query]");
            if !classes.by_shape.is_empty() {
                classes.report(self.token, i);
            }
            if twins.busy>0 {twins.report(self.token,i);}
        }
        Some(())
    }
}

#[derive(Default)]
struct Twins {
    roles: [Totals;2],
    by_shape:std::collections::BTreeMap<Shape,Row>,
    colour:u64,
    plane:u64,
    busy:u64,
    increment:u64,
}

impl Twins {
    fn add(&mut self,t:&Texture,plane:bool)->Option<()> {
        self.roles[usize::from(!t.render)].add(t)?;
        if plane {self.plane+=1;} else {self.colour+=1;}
        let shape=t.committed?;
        if Some(shape.bytes)!=t.bytes {return None;}
        let mut row=[1,shape.bytes,0,0];
        row[if t.render {2}else{3}]=t.phase[Phase::Committed as usize];
        add(self.by_shape.entry(shape).or_default(),row);
        Some(())
    }

    fn check(&mut self,textures:&[Texture],a:Instant,b:Instant,primary:u64)->Option<()> {
        self.busy=coverage_of(textures,a,b,|t| t.twin.is_some())?.0;
        let combined=coverage_of(textures,a,b,|_|true)?.0;
        self.increment=combined.checked_sub(primary)?;
        let mut row=[0;4];
        for r in self.by_shape.values(){add(&mut row,*r);}
        let [render,others]=&self.roles;
        (self.increment<=self.busy && self.busy<=combined &&
          row==[render.count+others.count,render.bytes+others.bytes,render.phases[2],others.phases[2]]
          && row[0]==self.colour+self.plane).then_some(())
    }

    fn report(&self,token:u64,offset:usize){
        let mut shapes=self.by_shape.iter().collect::<Vec<_>>();
        shapes.sort_unstable_by_key(|(_,r)|std::cmp::Reverse(r[2]+r[3]));
        tracing::info!(token,offset,colour=self.colour,plane=self.plane,
            twin_union_us=self.busy/1000,twin_increment_us=self.increment/1000,
            render=?self.roles[0],others=?self.roles[1],top=?&shapes[..shapes.len().min(4)],
            "C3HUNT reset twins: check=ok phases_ns=[0,0,committed,0,query]");
    }
}

// C3HUNT: model only fresh non-overlapping 64 KiB-aligned slices, never
// reusing a descriptor, resource, memory contents or old heap. These shapes
// describe successful allocations, not equivalence keys for resource reuse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    width: u64,
    height: u32,
    format: u32,
    layers: u16,
    mips: u16,
    flags: u32,
    simple: bool,
    state: u32,
    cast: bool,
    clear: bool,
    addressed: bool,
    bytes: u64,
    alignment: u64,
}

const PAGE: u64 = 64 << 10;
const SLAB: u64 = 8 << 20;
const CAP: u64 = 128 << 20;

impl Shape {
    fn kind(&self) -> usize {
        // D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, DEPTH_STENCIL and
        // UNORDERED_ACCESS are 1, 2 and 4 respectively.
        if self.flags & 2 != 0 {
            0
        } else if self.flags & 1 != 0 {
            1
        } else if self.flags & !4 != 0 || !self.simple {
            2
        } else if self.cast {
            3
        } else if self.clear {
            4
        } else if self.alignment != PAGE
            || self.bytes == 0
            || self.bytes > 2 << 20
            || self.bytes % PAGE != 0
        {
            5
        } else if self.flags == 4 {
            6
        } else {
            7
        }
    }

    fn size(&self) -> usize {
        match self.bytes {
            ..=65536 => 0,
            ..=262144 => 1,
            ..=1048576 => 2,
            ..=2097152 => 3,
            ..=8388608 => 4,
            _ => 5,
        }
    }
}

#[derive(Default)]
struct Slabs {
    end: u64,
    reserved: u64,
}

impl Slabs {
    fn place(&mut self, shape: &Shape) -> bool {
        if shape.kind() < 6 {
            return false;
        }
        if self.end + shape.bytes > self.reserved {
            if self.reserved == CAP {
                return false;
            }
            self.end = self.reserved;
            self.reserved += SLAB;
        }
        self.end += shape.bytes;
        true
    }
}

// Count, allocation bytes, render and other CreateCommittedResource3 ns.
type Row = [u64; 4];
fn add(row: &mut Row, values: Row) {
    for (n, v) in row.iter_mut().zip(values) {
        *n += v;
    }
}

#[derive(Default)]
struct Classes {
    by_shape: std::collections::BTreeMap<Shape, Row>,
    kinds: [Row; 8],
    sizes: [Row; 6],
    total: Row,
    unclassified: Row,
    accepted: Row,
    refused: Row,
    slabs: Slabs,
}

impl Classes {
    fn add(&mut self, t: &Texture) -> Option<()> {
        let ns = t.phase[Phase::Committed as usize];
        let mut row = [1, t.bytes.unwrap_or(0), 0, 0];
        row[if t.render { 2 } else { 3 }] = ns;
        let Some(shape) = t.committed else {
            // A failed attempt or a retry ending up placed is not a
            // successful committed resource. Keep its time separate.
            if ns > 0 {
                add(&mut self.unclassified, row);
            }
            return Some(());
        };
        if t.bytes != Some(shape.bytes) {
            return None;
        }
        add(&mut self.total, row);
        add(self.by_shape.entry(shape).or_default(), row);
        add(&mut self.kinds[shape.kind()], row);
        add(&mut self.sizes[shape.size()], row);
        if self.slabs.place(&shape) {
            add(&mut self.accepted, row);
        } else {
            add(&mut self.refused, row);
        }
        Some(())
    }

    fn check(&self, roles: &[Totals; 2]) -> Option<()> {
        for i in 0..4 {
            let total = self.total[i];
            if self.by_shape.values().map(|r| r[i]).sum::<u64>() != total
                || self.kinds.iter().map(|r| r[i]).sum::<u64>() != total
                || self.sizes.iter().map(|r| r[i]).sum::<u64>() != total
                || self.accepted[i] + self.refused[i] != total
            {
                return None;
            }
        }
        for (i, role) in roles.iter().enumerate() {
            if self.total[i + 2] + self.unclassified[i + 2]
                != role.phases[Phase::Committed as usize]
            {
                return None;
            }
        }
        (self.slabs.reserved <= CAP
            && self.accepted[1] <= self.slabs.end
            && self.slabs.end <= self.slabs.reserved)
            .then_some(())
    }

    fn report(&self, token: u64, offset: usize) {
        let mut top = self.by_shape.iter().collect::<Vec<_>>();
        top.sort_unstable_by_key(|(_, r)| std::cmp::Reverse(r[2] + r[3]));
        tracing::info!(
            token, offset, total=?self.total, failed_or_retried=?self.unclassified,
            kinds=?self.kinds, sizes=?self.sizes, shapes=top.len(),
            simulated=?self.accepted, simulated_reserved=self.slabs.reserved,
            "C3HUNT reset classes: check=ok [count,bytes,render_ns,others_ns] kinds=[depth,target,special,cast,clear,size_or_alignment,uav,plain] sizes_kib=[64,256,1024,2048,8192,larger]"
        );
        if offset <= 1 {
            tracing::info!(token, offset, top=?&top[..top.len().min(5)], "C3HUNT reset classes: committed shapes by cost");
        }
    }
}

fn signed_us(base: Instant, at: Instant) -> i64 {
    if at >= base {
        (ns(base, at) / 1000) as i64
    } else {
        -((ns(at, base) / 1000) as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resetspan_models_fresh_slices_and_rejects_bad_splits() {
        let simple = Shape {
            simple: true,
            bytes: 2 << 20,
            alignment: PAGE,
            ..Shape::default()
        };
        let mut slabs = Slabs::default();
        assert!(!slabs.place(&Shape {
            cast: true,
            ..simple
        }));
        assert!(!slabs.place(&Shape { flags: 1, ..simple }));
        assert!(!slabs.place(&Shape { flags: 2, ..simple }));
        assert!(!slabs.place(&Shape {
            alignment: 4096,
            ..simple
        }));
        assert_eq!(slabs.reserved, 0);
        for _ in 0..64 {
            assert!(slabs.place(&simple));
        }
        assert_eq!(slabs.reserved, CAP);
        assert!(!slabs.place(&simple));
        let at = Instant::now();
        let t = Texture {
            twin:None,
            start: at,
            end: at + std::time::Duration::from_nanos(10),
            render: true,
            phase: [0, 0, 9, 0, 1],
            bytes: Some(simple.bytes),
            committed: Some(simple),
        };
        let mut classes = Classes::default();
        classes.add(&t).unwrap();
        let mut roles = [Totals::default(), Totals::default()];
        assert!(classes.check(&roles).is_none());
        roles[0].add(&t).unwrap();
        classes.check(&roles).unwrap();
        assert_eq!(classes.accepted, [1, simple.bytes, 9, 0]);
        classes.sizes[3][0] = 0;
        assert!(classes.check(&roles).is_none());
    }
    #[test]
    fn resetspan_clips_overlaps_and_checks_thread_totals() {
        let base = Instant::now();
        let at = |n| base + std::time::Duration::from_nanos(n);
        let item = |a, b| Texture {
            twin:None,
            start: at(a),
            end: at(b),
            render: false,
            phase: [1, 2, 0, 0, 0],
            bytes: Some(12),
            committed: None,
        };
        let ts = [item(0, 10), item(4, 8), item(7, 13), item(15, 22)];
        assert_eq!(coverage(&ts, at(3), at(16)), Some((11, 2)));
        assert_eq!(coverage(&ts, at(24), at(30)), Some((0, 6)));
        let pair=[item(0,10), Texture{twin:Some(false),committed:Some(Shape{bytes:12,..Shape::default()}), ..item(5,15)}];
        let mut twins=Twins::default();
        twins.add(&pair[1],false).unwrap();
        let (primary,_)=coverage(&pair,at(0),at(20)).unwrap();
        twins.check(&pair,at(0),at(20),primary).unwrap();
        assert_eq!((primary,twins.busy,twins.increment),(10,10,5));
        twins.plane+=1;
        assert!(twins.check(&pair,at(0),at(20),primary).is_none());
        let mut totals = Totals::default();
        for t in &ts {
            totals.add(t).unwrap();
        }
        assert_eq!(
            (totals.total_ns, totals.other_ns, totals.bytes),
            (27, 15, 48)
        );
        assert_eq!(totals.add(&item(0, 2)), None);
    }
}
