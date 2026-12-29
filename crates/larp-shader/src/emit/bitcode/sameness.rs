//! Whether two translations of one program do the same: a finished module is run here for one
//! lane, on numbers made from a seed, and what it stores, writes out and samples is compared
//! (docs/topics/shader-size.md "Fewer instructions for the driver").
//!
//! What the clean-up may rely on is what holds here too: memory reads the same at one address
//! until something is stored, a dword past every buffer reads 0, the host's lists hold what the
//! host writes there ([`word_of_list`]). Everything else an instruction gives (a texture's
//! texel, a sine) is a number made from its operands: the same operands, the same number.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use super::opt::{self, Effect};
use super::{Attr, Bin, Cast, Const, Module, Op, Rmw, Term, Ty, TypeDef, V, pred, successors};
use crate::emit::shader::{
    BYTES_IN_HEAP, CONSTANTS_REACH, OFFSET_LIMIT, ROOT_CBV_SPACE, SLOT_SHIFTS, SLOT_STRIDES, SLOT_STRIDES_COUNT, SLOT_TABLES,
};

thread_local! {
    /// The passes of this thread's translations, for `emit::shader_opt`.
    pub static PASSES: Cell<Option<u32>> = const { Cell::new(None) };
    /// The seeds to run each finished module with.
    static SEEDS: Cell<u64> = const { Cell::new(0) };
    /// Whether a barrier counts as a store (None: as the module's own stores say).
    static BARRIERS: Cell<Option<bool>> = const { Cell::new(None) };
    static RUNS: RefCell<Vec<Run>> = const { RefCell::new(Vec::new()) };
    static COUNT: Cell<[usize; 2]> = const { Cell::new([0; 2]) };
    /// C4MESH: what became of the last mesh program asked for as a vertex program.
    pub static UNMESHED: Cell<&'static str> = const { Cell::new("") };
    /// Its first-lane reads that are the lane's own value now, those that are thread 0's, and its descriptors marked as not every
    /// lane's.
    pub static LANES: Cell<[usize; 3]> = const { Cell::new([0; 3]) };
    /// The first-lane reads of a mesh program in which [`written`] gives the others what thread 0, run before them, had; how many
    /// it gave, and how many kept their own as thread 0 did not come by.
    static LED: RefCell<HashMap<u32, Option<u64>>> = RefCell::new(HashMap::new());
    static GAVE: Cell<[usize; 2]> = const { Cell::new([0; 2]) };
    /// The least own value a run had at one of these where thread 0 had another: from that thread on the group's counts are not one,
    /// which the title's never are.
    static LEAST: Cell<u64> = const { Cell::new(u64::MAX) };
    /// What each first-lane read of a run of [`written`] was given: the instruction, the lane's own value.
    static FIRSTS: RefCell<Vec<(u32, u64)>> = const { RefCell::new(Vec::new()) };
    /// A run of [`written`] read less than 16 bytes before a buffer's start ([`Run::edge`]).
    static EDGE: Cell<bool> = const { Cell::new(false) };
    /// The descriptors a run of [`written`] picked that are not marked so: the instruction, the index.
    static PICKS: RefCell<Vec<(u32, u64)>> = const { RefCell::new(Vec::new()) };
    /// C4MESH: what a test does with a finished module.
    static WITH: RefCell<Option<With>> = const { RefCell::new(None) };
}

type With = Box<dyn FnOnce(&Module)>;

/// What a module did: every instruction with an effect, with its operands.
#[derive(Debug, Default, PartialEq, Eq)]
struct Run {
    did: Vec<Vec<u64>>,
    names: Vec<String>,
    steps: usize,
    ended: bool,
    /// It read or wrote less than 16 bytes before a buffer's start (`Module::widen` says what
    /// is then not the same).
    edge: bool,
}

const STEPS: usize = 60_000;

/// A finished module: runs it where a test on this thread asked.
pub fn seen(m: &Module) {
    if let Some(with) = WITH.take() {
        return with(m);
    }
    let seeds = SEEDS.get();
    if seeds == 0 {
        return;
    }
    let barriers = BARRIERS.get().unwrap_or_else(|| m.stores_to_buffers());
    BARRIERS.set(Some(barriers));
    let runs: Vec<Run> = (0..seeds).map(|s| Lane::new(m, s, barriers).run()).collect();
    RUNS.set(runs);
    let (mut all, mut reads) = (0, 0);
    for blk in &m.blocks {
        for &i in blk.phis.iter().chain(&blk.body) {
            all += 1;
            if let Op::Call(f, _) = &m.insts[i as usize].op {
                reads += usize::from(m.funcs[*f as usize].name.starts_with("dx.op.rawBufferLoad"));
            }
        }
    }
    COUNT.set([all, reads]);
}

#[derive(Debug, Clone, PartialEq)]
enum Val {
    N(u64),
    S(Vec<Val>),
    /// A handle: the host's own table it is, and what tells it from others.
    H(Option<u8>, u64),
    P(u32, u64),
}

fn mix(a: u64, b: u64) -> u64 {
    let mut x = a.rotate_left(23) ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A dword such as programs meet: small numbers, floats of ordinary size, ends of the range.
fn word(h: u64) -> u32 {
    let low = h as u32;
    let part = (low & 0xFFFF) as f32;
    match h >> 60 {
        0 => 0,
        1 => u32::MAX,
        2 | 3 => low & 15,
        4 => low & 0xFF,
        5 => low & 0xFFFF,
        6 => (part / 65536.0).to_bits(),
        7 => (part / 65536.0 - 0.5).to_bits(),
        8 => (part / 64.0 - 512.0).to_bits(),
        9 => 1.0f32.to_bits(),
        10 => 0x8000_0000,
        // Before a buffer's start, by whole pages: no dwords of one record lie on both sides
        // (`Module::widen` says what is then not the same).
        11 => (0u32).wrapping_sub((low & 0xFF) << 12),
        _ => low,
    }
}

/// What the host writes in a list of view slots: a slot, or bytes in the heap view.
fn word_of_list(h: u64) -> u32 {
    let n = (h >> 8) as u32;
    if h & 1 == 0 { n % SLOT_STRIDES_COUNT } else { BYTES_IN_HEAP | n % (CONSTANTS_REACH / 16) as u32 }
}

struct Lane<'m> {
    m: &'m Module,
    effects: Vec<Effect>,
    seed: u64,
    barriers: bool,
    values: Vec<Option<Val>>,
    memory: HashMap<(u32, u64), u64>,
    /// Stores to buffers so far, and everything with an effect.
    stores: u64,
    writes: u64,
    run: Run,
    /// C4MESH: the thread in its group, the group, the vertex drawn, where a test asks for these.
    at: Option<[u64; 3]>,
    /// The instruction it is at.
    now: u32,
    /// Half of the dwords are three small numbers of 7 bits, as a meshlet's corners and counts are, a quarter 0 to 3.
    small: bool,
    /// Ends after so many instructions.
    most: usize,
}

impl<'m> Lane<'m> {
    fn new(m: &'m Module, seed: u64, barriers: bool) -> Self {
        Lane {
            m,
            effects: m.effects(),
            seed: mix(seed, 77),
            barriers,
            values: vec![None; m.insts.len()],
            memory: HashMap::new(),
            stores: 0,
            writes: 0,
            run: Run::default(),
            at: None,
            now: 0,
            small: false,
            most: STEPS,
        }
    }

    fn ty(&self, t: Ty) -> &'m TypeDef {
        &self.m.types[t.0 as usize]
    }

    fn bits(&self, t: Ty) -> Option<u32> {
        match self.ty(t) {
            TypeDef::Int(b) => Some(*b),
            _ => None,
        }
    }

    fn constant(&self, i: u32) -> Val {
        let (ty, c) = &self.m.consts[i as usize];
        match c {
            Const::Int(x) => {
                let bits = self.bits(*ty).unwrap_or(64);
                Val::N(*x as u64 & if bits >= 64 { !0 } else { (1 << bits) - 1 })
            }
            Const::Float(x) => Val::N(u64::from(*x)),
            Const::Undef => Val::N(0),
            Const::Aggregate(f) => Val::S(f.iter().map(|&f| self.constant(f)).collect()),
        }
    }

    fn get(&self, v: V) -> Val {
        match v {
            V::Const(i) => self.constant(i),
            V::Inst(i) => self.values[i as usize].clone().unwrap_or_else(|| panic!("%{i} is read before it is made")),
            V::Global(g) => Val::P(g, 0),
            V::Func(_) => panic!("a function as a value"),
        }
    }

    fn n(&self, v: V) -> u64 {
        match self.get(v) {
            Val::N(x) => x,
            v => panic!("{v:?} is no number"),
        }
    }

    fn flat(&self, v: Val, into: &mut Vec<u64>) {
        match v {
            Val::N(x) => into.push(x),
            Val::H(_, k) => into.push(k),
            Val::P(g, i) => into.extend([u64::from(g), i]),
            Val::S(f) => f.into_iter().for_each(|f| self.flat(f, into)),
        }
    }

    /// The value of type `t` made from `h`.
    fn made(&self, t: Ty, h: u64) -> Val {
        match self.ty(t) {
            TypeDef::Int(32) | TypeDef::Float => Val::N(u64::from(word(h))),
            TypeDef::Int(b) => Val::N(h >> 7 & if *b >= 64 { !0 } else { (1 << b) - 1 }),
            TypeDef::Double => Val::N(f64::from(f32::from_bits(word(h))).to_bits()),
            TypeDef::Struct(_, f) => Val::S(f.iter().enumerate().map(|(i, &f)| self.made(f, mix(h, i as u64))).collect()),
            TypeDef::Array(n, f) => Val::S((0..*n).map(|i| self.made(*f, mix(h, u64::from(i)))).collect()),
            _ => Val::N(0),
        }
    }

    /// The dword at byte `at` of the raw buffer behind a handle.
    fn word(&self, h: u64) -> u32 {
        match h >> 60 {
            // (A loop goes round as often as some dword says.)
            8 | 9 if self.small => 0,
            10 | 11 if self.small => h as u32 & 3,
            k @ 0..8 if self.small => [0, 8, 16].map(|s| ((h >> s & 31) + 8 * (k & 3)) as u32).into_iter().rev().fold(0, |w, f| w << 7 | f),
            _ => word(h),
        }
    }

    fn dword(&self, table: Option<u8>, key: u64, at: u64) -> u64 {
        if at + 4 > CONSTANTS_REACH {
            return 0;
        }
        let h = mix(mix(self.seed, key), at);
        u64::from(match table {
            Some(SLOT_TABLES) => word_of_list(h),
            Some(SLOT_SHIFTS) => (h >> 8 & 3) as u32 * 4,
            Some(SLOT_STRIDES) => word(h),
            _ => self.word(mix(h, self.stores)),
        })
    }

    fn float(op: Bin, a: u64, b: u64, wide: bool) -> u64 {
        if wide {
            let (a, b) = (f64::from_bits(a), f64::from_bits(b));
            return match op {
                Bin::Add => a + b,
                Bin::Sub => a - b,
                Bin::Mul => a * b,
                Bin::URem => a % b,
                _ => a / b,
            }
            .to_bits();
        }
        let (a, b) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
        u64::from(
            match op {
                Bin::Add => a + b,
                Bin::Sub => a - b,
                Bin::Mul => a * b,
                Bin::URem => a % b,
                _ => a / b,
            }
            .to_bits(),
        )
    }

    fn whole(op: Bin, a: u64, b: u64, bits: u32) -> u64 {
        let mask = if bits >= 64 { !0 } else { (1u64 << bits) - 1 };
        let signed = |x: u64| if bits < 64 && x >> (bits - 1) & 1 != 0 { (x | !mask) as i64 } else { x as i64 };
        let by = (b % u64::from(bits)) as u32;
        mask & match op {
            Bin::Add => a.wrapping_add(b),
            Bin::Sub => a.wrapping_sub(b),
            Bin::Mul => a.wrapping_mul(b),
            Bin::UDiv => a.checked_div(b).unwrap_or(!0),
            Bin::SDiv => signed(a).checked_div(signed(b)).unwrap_or(-1) as u64,
            Bin::URem => a.checked_rem(b).unwrap_or(!0),
            Bin::Shl => a << by,
            Bin::LShr => a >> by,
            Bin::AShr => (signed(a) >> by) as u64,
            Bin::And => a & b,
            Bin::Or => a | b,
            Bin::Xor => a ^ b,
        }
    }

    fn compare(&self, p: u8, a: V, b: V) -> bool {
        let t = self.m.type_of(a);
        let (x, y) = (self.n(a), self.n(b));
        if p < 32 {
            let (x, y) = match self.ty(t) {
                TypeDef::Double => (f64::from_bits(x), f64::from_bits(y)),
                _ => (f64::from(f32::from_bits(x as u32)), f64::from(f32::from_bits(y as u32))),
            };
            return if x.is_nan() || y.is_nan() {
                p & 8 != 0
            } else {
                (p & 1 != 0 && x == y) || (p & 2 != 0 && x > y) || (p & 4 != 0 && x < y)
            };
        }
        let bits = self.bits(t).unwrap_or(64);
        let s = |x: u64| Self::whole(Bin::AShr, x << (64 - bits), u64::from(64 - bits), 64) as i64;
        match p - 32 {
            0 => x == y,
            1 => x != y,
            2 => x > y,
            3 => x >= y,
            4 => x < y,
            5 => x <= y,
            6 => s(x) > s(y),
            7 => s(x) >= s(y),
            8 => s(x) < s(y),
            _ => s(x) <= s(y),
        }
    }

    fn call(&mut self, ty: Ty, f: u32, args: &[V]) -> Val {
        let func = &self.m.funcs[f as usize];
        let name = func.name.strip_prefix("dx.op.").unwrap_or(&func.name);
        let class = name.split('.').next().unwrap_or(name);
        let code = args.first().and_then(|&a| self.m.int_value(a)).unwrap_or(-1);
        let f32s = |l: &Self, n: usize| f32::from_bits(l.n(args[n]) as u32);
        let float = |x: f32| Val::N(u64::from(x.to_bits()));
        if let Some([thread, group, vertex]) = self.at {
            match code {
                4 => return Val::N([vertex, group][self.n(args[1]) as usize]),
                94 | 95 => return Val::N(if self.n(args[1]) == 0 { [group, thread][code as usize - 94] } else { 0 }),
                96 => return Val::N(thread),
                _ => {}
            }
        }
        match (class, code) {
            ("createHandleFromBinding", _) => {
                let mut k = Vec::new();
                args[1..3].iter().for_each(|&a| self.flat(self.get(a), &mut k));
                // The first register, the last, the space, the class; the index.
                let own = k[2] == u64::from(ROOT_CBV_SPACE) && k[3] == 0;
                return Val::H(own.then_some(k[0] as u8), k.iter().fold(1, |h, &x| mix(h, x)));
            }
            ("createHandleFromHeap", _) => {
                if self.at.is_some() && self.n(args[3]) == 0 {
                    PICKS.with_borrow_mut(|p| p.push((self.now, self.n(args[1]))));
                }
                return Val::H(None, mix(mix(2, self.n(args[1])), self.n(args[2])));
            }
            ("annotateHandle", _) => return self.get(args[1]),
            ("binary", 35 | 36) => {
                let (a, b) = (f32s(self, 1), f32s(self, 2));
                return float(if code == 35 { a.max(b) } else { a.min(b) });
            }
            ("binary", 37..=40) if self.bits(ty) == Some(32) => {
                let (a, b) = (self.n(args[1]) as u32, self.n(args[2]) as u32);
                self.run.edge |= b == OFFSET_LIMIT && a > u32::MAX - 16;
                return Val::N(u64::from(match code {
                    37 => (a as i32).max(b as i32) as u32,
                    38 => (a as i32).min(b as i32) as u32,
                    39 => a.max(b),
                    _ => a.min(b),
                }));
            }
            // The console's waves have 64 lanes.
            ("waveGetLaneIndex", _) => return Val::N(self.seed >> 9 & 63),
            ("unaryBits", 31) => return Val::N(u64::from((self.n(args[1])).count_ones())),
            ("unary", 30) if self.bits(ty) == Some(32) => return Val::N(u64::from((self.n(args[1]) as u32).reverse_bits())),
            ("unary", 6) => return float(f32s(self, 1).abs()),
            ("unary", 7) => return float(f32s(self, 1).max(0.0).min(1.0)),
            ("tertiary", 46) => return float(f32s(self, 1) * f32s(self, 2) + f32s(self, 3)),
            ("waveReadLaneFirst", _) if self.at.is_some() && LED.with_borrow(|l| l.contains_key(&self.now)) => {
                let own = self.n(args[1]);
                let leads = self.at.is_some_and(|at| at[0] == 0);
                let first = LED.with_borrow_mut(|l| {
                    if leads {
                        l.insert(self.now, Some(own));
                    }
                    l[&self.now]
                });
                if first.is_some_and(|first| first != own) {
                    LEAST.set(LEAST.get().min(own));
                }
                let mut gave = GAVE.get();
                gave[usize::from(first.is_none())] += usize::from(!leads);
                GAVE.set(gave);
                return Val::N(first.unwrap_or(own));
            }
            // One lane runs.
            ("waveReadLaneFirst" | "waveReadLaneAt" | "quadReadLaneAt" | "waveAnyTrue" | "waveAllTrue", _) => {
                if class == "waveReadLaneFirst" && self.at.is_some() {
                    FIRSTS.with_borrow_mut(|f| f.push((self.now, self.n(args[1]))));
                }
                return self.get(args[1]);
            }
            ("cbufferLoadLegacy", _) => {
                let Val::H(_, k) = self.get(args[1]) else { panic!("no handle") };
                let row = mix(mix(self.seed, k), self.n(args[2]));
                return Val::S((0..4).map(|c| Val::N(u64::from(self.word(mix(row, c))))).collect());
            }
            ("rawBufferLoad", _) => {
                let Val::H(table, k) = self.get(args[1]) else { panic!("no handle") };
                let at = self.n(args[2]);
                let mask = self.n(args[4]);
                let mut v: Vec<Val> = (0..4)
                    .map(|c| Val::N(if mask >> c & 1 != 0 { self.dword(table, k, at + 4 * c) } else { 0xDEAD_BEEF }))
                    .collect();
                v.push(Val::N(1));
                return Val::S(v);
            }
            _ => {}
        }
        let mut did = vec![mix(code as u64, 5)];
        args.iter().for_each(|&a| self.flat(self.get(a), &mut did));
        match self.effects[f as usize] {
            Effect::Writes => {
                // A store past every buffer changes nothing, wherever.
                let at = match class {
                    "rawBufferStore" | "atomicCompareExchange" => 3,
                    "atomicBinOp" => 4,
                    _ => 0,
                };
                if at != 0 && did[at] >= CONSTANTS_REACH {
                    did[at] = u64::MAX;
                }
                let stores = class.starts_with("rawBufferStore") || class.starts_with("bufferStore") || class.starts_with("atomic");
                self.stores += u64::from(stores || (self.barriers && func.attr == Some(Attr::NoDuplicate)));
                self.writes += 1;
                let h = did.iter().fold(mix(self.seed, self.writes), |h, &x| mix(h, x));
                self.run.did.push(did);
                self.run.names.push(func.name.clone());
                self.made(ty, h)
            }
            what => {
                let since = match what {
                    // (Its outputs change no memory.)
                    Effect::Reads if self.at.is_some() => 0,
                    Effect::Reads if class.starts_with("bufferLoad") => self.stores,
                    Effect::Reads => self.writes,
                    _ => 0,
                };
                self.made(ty, did.iter().fold(mix(self.seed, since), |h, &x| mix(h, x)))
            }
        }
    }

    fn cell(&self, p: V) -> (u32, u64) {
        match self.get(p) {
            Val::P(g, i) => (g, i),
            v => panic!("{v:?} is no pointer"),
        }
    }

    fn held(&self, at: (u32, u64)) -> u64 {
        if let Some(i) = self.m.globals[at.0 as usize].init
            && let Val::S(f) = self.constant(i)
        {
            return match f.get(at.1 as usize) {
                Some(Val::N(x)) => *x,
                _ => 0,
            };
        }
        self.memory.get(&at).copied().unwrap_or_else(|| u64::from(word(mix(mix(self.seed, 9), mix(u64::from(at.0), at.1)))))
    }

    fn keep(&mut self, at: (u32, u64), x: u64) {
        self.memory.insert(at, x);
        self.run.did.push(vec![u64::from(at.0), at.1, x]);
        self.run.names.push("shared memory".into());
        self.writes += 1;
    }

    fn step(&mut self, i: u32) -> Val {
        self.now = i;
        let inst = &self.m.insts[i as usize];
        match &inst.op {
            &Op::Bin(op, a, b) => {
                let (x, y) = (self.n(a), self.n(b));
                Val::N(match self.bits(inst.ty) {
                    Some(bits) => Self::whole(op, x, y, bits),
                    None => Self::float(op, x, y, matches!(self.ty(inst.ty), TypeDef::Double)),
                })
            }
            &Op::Cmp(p, a, b) => Val::N(u64::from(self.compare(p, a, b))),
            &Op::Select(c, a, b) => self.get(if self.n(c) != 0 { a } else { b }),
            &Op::Extract(a, n) => match self.get(a) {
                Val::S(f) => f[n as usize].clone(),
                v => panic!("a part of {v:?}"),
            },
            &Op::Cast(op, a) => {
                let from = self.m.type_of(a);
                let x = self.n(a);
                let wide = matches!(self.ty(from), TypeDef::Double);
                let f = if wide { f64::from_bits(x) } else { f64::from(f32::from_bits(x as u32)) };
                let to = self.bits(inst.ty).unwrap_or(64);
                let mask = if to >= 64 { !0 } else { (1u64 << to) - 1 };
                let signed = |bits: u32| Self::whole(Bin::AShr, x << (64 - bits), u64::from(64 - bits), 64) as i64;
                let number = |f: f64| match self.ty(inst.ty) {
                    TypeDef::Double => f.to_bits(),
                    _ => u64::from((f as f32).to_bits()),
                };
                Val::N(match op {
                    Cast::Trunc | Cast::ZExt | Cast::Bitcast => x & mask,
                    Cast::SExt => signed(self.bits(from).unwrap_or(64)) as u64 & mask,
                    Cast::FpToUi => u64::from(f as u32) & mask,
                    Cast::FpToSi => u64::from(f as i32 as u32) & mask,
                    Cast::UiToFp => number(x as f64),
                    Cast::SiToFp => number(signed(self.bits(from).unwrap_or(64)) as f64),
                })
            }
            Op::Gep(_, p, idx) => {
                let (g, _) = self.cell(*p);
                Val::P(g, self.n(*idx.last().expect("an index")))
            }
            &Op::Load(p) => Val::N(self.held(self.cell(p))),
            &Op::Store(p, x) => {
                let (at, x) = (self.cell(p), self.n(x));
                self.keep(at, x);
                Val::N(0)
            }
            &Op::AtomicRmw(op, p, x) => {
                let (at, x) = (self.cell(p), self.n(x) as u32);
                let old = self.held(at) as u32;
                let new = match op {
                    Rmw::Xchg => x,
                    Rmw::Add => old.wrapping_add(x),
                    Rmw::Sub => old.wrapping_sub(x),
                    Rmw::And => old & x,
                    Rmw::Or => old | x,
                    Rmw::Xor => old ^ x,
                    Rmw::Max => (old as i32).max(x as i32) as u32,
                    Rmw::Min => (old as i32).min(x as i32) as u32,
                    Rmw::UMax => old.max(x),
                    Rmw::UMin => old.min(x),
                };
                self.keep(at, u64::from(new));
                Val::N(u64::from(old))
            }
            &Op::CmpXchg(p, e, x) => {
                let (at, e, x) = (self.cell(p), self.n(e), self.n(x));
                let old = self.held(at);
                self.keep(at, if old == e { x } else { old });
                Val::S(vec![Val::N(old), Val::N(u64::from(old == e))])
            }
            Op::Call(f, args) => self.call(inst.ty, *f, args),
            Op::Phi(_) => unreachable!("a join in a block's body"),
        }
    }

    fn run(mut self) -> Run {
        let m = self.m;
        let (mut b, mut from) = (0usize, usize::MAX);
        loop {
            let joins: Vec<(u32, Val)> = m.blocks[b]
                .phis
                .iter()
                .map(|&p| {
                    let Op::Phi(incoming) = &m.insts[p as usize].op else { unreachable!() };
                    let v = incoming.iter().find(|i| i.1 == from).unwrap_or_else(|| panic!("no value on an edge")).0;
                    (p, self.get(v))
                })
                .collect();
            for (p, v) in joins {
                self.values[p as usize] = Some(v);
            }
            for &i in &m.blocks[b].body {
                let v = self.step(i);
                self.values[i as usize] = Some(v);
            }
            self.run.steps += 1 + m.blocks[b].body.len();
            if self.run.steps > self.most {
                return self.run;
            }
            from = b;
            b = match m.blocks[b].term {
                Some(Term::Br(t)) => t,
                Some(Term::CondBr(c, t, f)) => {
                    if self.n(c) != 0 { t } else { f }
                }
                _ => {
                    self.run.ended = true;
                    return self.run;
                }
            };
            debug_assert!(successors(m.blocks[from].term).contains(&b));
        }
    }
}

/// The first difference of two runs: where one was cut short, over what both did.
fn differ(a: &Run, b: &Run) -> Option<String> {
    let n = a.did.len().min(b.did.len());
    if let Some(i) = (0..n).find(|&i| a.did[i] != b.did[i] || a.names[i] != b.names[i]) {
        return Some(format!("effect {i}: {} {:x?} is {} {:x?}", a.names[i], a.did[i], b.names[i], b.did[i]));
    }
    let short = if a.did.len() < b.did.len() { a } else { b };
    (a.did.len() != b.did.len() && short.ended).then(|| format!("{} effects are {}", a.did.len(), b.did.len()))
}

/// The runs of `container`'s translation with `passes`, and its instructions and raw reads.
fn runs(container: &[u8], passes: u32, seeds: u64) -> Option<(Vec<Run>, [usize; 2])> {
    PASSES.set(Some(passes));
    SEEDS.set(seeds);
    RUNS.take();
    let made = crate::emit::translate(container).is_ok();
    PASSES.set(None);
    SEEDS.set(0);
    made.then(|| (RUNS.take(), COUNT.get()))
}

/// The containers of `LARP_CENSUS_DIR` (a cache's `pipelines` folder, only read).
fn census() -> Vec<Vec<u8>> {
    let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
    let file = std::fs::read(dir.join("created-shaders.bin")).expect("the containers");
    let mut programs = Vec::new();
    let mut at = 8;
    while let Some(n) = file.get(at..at + 4) {
        let n = u32::from_le_bytes(n.try_into().unwrap()) as usize;
        let Some(c) = file.get(at + 4..at + 4 + n) else { break };
        programs.push(c.to_vec());
        at += 4 + n;
    }
    programs
}

/// A pixel program that takes the quad sample mask itself is, byte for byte, the variant it had
/// (`emit::masks_itself`), and every other one is what it was.
#[test]
#[ignore = "reads the user's programs; a minute of the whole processor"]
fn a_program_that_masks_itself_is_its_variant() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let programs = census();
    let (next, own, other) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        for _ in 0..14 {
            let work = || loop {
                let Some(c) = programs.get(next.fetch_add(1, Relaxed)) else { break };
                let Ok(parsed) = crate::Container::parse(c) else { continue };
                let Ok(native) = crate::emit::translated_program(&parsed) else { continue };
                if native.stage != crate::HwStage::Ps {
                    continue;
                }
                let with = |passes: u32, f: fn(&[u8]) -> Result<crate::emit::HostShader, crate::emit::ShaderError>| {
                    PASSES.set(Some(passes));
                    let made = f(c).ok();
                    PASSES.set(None);
                    made
                };
                let itself = {
                    PASSES.set(Some(opt::ALL));
                    let itself = crate::emit::masks_itself(&native.io);
                    PASSES.set(None);
                    itself
                };
                let now = with(opt::ALL, crate::emit::translate);
                let was = if itself {
                    own.fetch_add(1, Relaxed);
                    with(opt::ALL & !opt::MASKS, crate::emit::translate_quad_masked)
                } else {
                    other.fetch_add(1, Relaxed);
                    with(opt::ALL & !opt::MASKS, crate::emit::translate)
                };
                assert!(now == was, "{}", &blake3::hash(c).to_hex()[..16]);
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap();
        }
    });
    let (own, other) = (own.into_inner(), other.into_inner());
    println!("pixel programs: {own} take the mask themselves, {other} have a variant");
    assert!(own > 1000 && other > 1000);
}

/// The user's programs do the same with and without the passes `LARP_SAME_PASSES` names (every
/// one but the quad mask's, which is another effect on purpose: the test above).
#[test]
#[ignore = "reads the user's programs; minutes of the whole processor"]
fn every_program_does_the_same() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let number = |name: &str, or: usize| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (base, now) = (number("LARP_SAME_BASE", 127) as u32, number("LARP_SAME_PASSES", (opt::ALL & !opt::MASKS) as usize) as u32);
    let (step, seeds) = (number("LARP_SAME_STEP", 1), number("LARP_SAME_SEEDS", 6) as u64);
    let programs = census();
    let programs: Vec<&[u8]> = programs.iter().map(Vec::as_slice).step_by(step).collect();
    let next = AtomicUsize::new(0);
    let sums = [const { AtomicUsize::new(0) }; 10];
    let add = |n: usize, by: usize| sums[n].fetch_add(by, Relaxed);
    let faults = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..number("LARP_SAME_THREADS", 14) {
            let work = || loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(&c) = programs.get(i) else { break };
                let name = blake3::hash(c).to_hex();
                BARRIERS.set(None);
                let made = std::panic::catch_unwind(|| (runs(c, now, seeds), runs(c, base, seeds)));
                let (a, b) = match made {
                    Ok((Some(a), Some(b))) => (a, b),
                    Ok((None, None)) => {
                        add(0, 1);
                        continue;
                    }
                    Ok(_) => {
                        faults.lock().unwrap().push(format!("{}: one of the two does not translate", &name[..16]));
                        continue;
                    }
                    Err(e) => {
                        let e = e.downcast_ref::<String>().cloned().unwrap_or_default();
                        faults.lock().unwrap().push(format!("{}: {e}", &name[..16]));
                        continue;
                    }
                };
                add(1, 1);
                for (n, (new, old)) in a.0.iter().zip(&b.0).enumerate() {
                    add(2, old.did.len());
                    add(3, usize::from(old.ended));
                    add(9, usize::from(old.edge));
                    if !old.edge && let Some(what) = differ(old, new) {
                        faults.lock().unwrap().push(format!("{} seed {n}: {what}", &name[..16]));
                        break;
                    }
                }
                // The comparison tells runs apart: other numbers, another run.
                add(4, usize::from(a.0.windows(2).any(|w| differ(&w[0], &w[1]).is_some())));
                add(5, b.1[0]);
                add(6, a.1[0]);
                add(7, b.1[1]);
                add(8, a.1[1]);
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap();
        }
    });
    let n = |i: usize| sums[i].load(Relaxed);
    println!(
        "{} programs run {seeds} times each ({} not translated): {} effects compared, {} runs to their end, {} left out for a read just \
         before a buffer, {} programs whose runs differ by their numbers\ninstructions {} -> {} ({:.1} %), raw reads {} -> {} ({:.1} %)",
        n(1), n(0), n(2), n(3), n(9), n(4), n(5), n(6), 100.0 * n(6) as f64 / n(5).max(1) as f64,
        n(7), n(8), 100.0 * n(8) as f64 / n(7).max(1) as f64
    );
    let faults = faults.into_inner().unwrap();
    println!("{} programs differ", faults.len());
    assert!(faults.is_empty(), "{:#?}", &faults[..faults.len().min(20)]);
    assert!(n(1) > 0 && n(4) * 2 > n(1), "the runs tell nothing");
}

/// Seeds below draw their dwords as [`word`] does; from here on most are what a meshlet holds.
const SEEDS_AS_THEY_COME: u64 = 24;

/// What a mesh program writes as thread `thread` of group `group`: its triangle's corners, and its vertex' outputs by element and
/// column; as a vertex program (`vertex`), the outputs.
fn written(m: &Module, seed: u64, at: [u64; 3]) -> Option<([u64; 3], std::collections::BTreeMap<(u64, u64), u64>)> {
    let mut lane = Lane::new(m, seed, false);
    (lane.at, lane.small) = (Some(at), seed >= SEEDS_AS_THEY_COME);
    // (The title's programs have up to ten loops in a row, of 256 rounds at most; up to three copies of one run in the vertex
    // program.)
    lane.most = if at[0] == u64::MAX { 64 * STEPS } else { 16 * STEPS };
    PICKS.take();
    FIRSTS.take();
    LEAST.set(u64::MAX);
    let run = lane.run();
    EDGE.set(EDGE.get() || run.edge);
    let (mut corners, mut outputs) = ([0; 3], std::collections::BTreeMap::new());
    for (did, name) in run.did.iter().zip(&run.names) {
        // (A number made of the code, then the arguments, the code itself first.)
        if name.contains("emitIndices") && did[2] == at[0] {
            corners = [did[3], did[4], did[5]];
        } else if name.contains("storeVertexOutput") || name.contains("storeOutput") {
            outputs.insert((did[2] << 32 | did[3], did[4]), did[5]);
        }
    }
    run.ended.then_some((corners, outputs))
}

thread_local! {
    /// What some vertices of a mesh program have ([`rows_of`]), and the element that is its position.
    static ROWS: Cell<Vec<(u64, u64)>> = const { Cell::new(Vec::new()) };
    static POSITION: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Each output of a few vertices of a mesh program, by its element and the vertex, as one number: two programs that place
/// their vertices alike have the same ones, as what they read depends on where they read it alone.
fn rows_of(m: &Module) -> Vec<(u64, u64)> {
    let mut rows = std::collections::BTreeMap::<u64, u64>::new();
    for seed in 0..6 {
        for vertex in [0, 1, 2, 5] {
            let Some((_, outputs)) = written(m, seed, [vertex, 3 + seed, 0]) else { continue };
            for ((element, column), x) in outputs {
                let row = rows.entry(element).or_default();
                *row = mix(mix(*row, mix(seed, vertex)), mix(column, x));
            }
        }
    }
    rows.into_iter().collect()
}

/// C4MESH: the title's mesh programs as vertex programs: each corner of each triangle has what the vertex it names has, a
/// culled one lies outside. Which can be one, and what the others are refused for. `LARP_MESH_ROWS=<file>`: a line a program
/// with its hash, whether it is a vertex program (`v`) or stays (`m`), its position's element (`-` for one that stays) and
/// [`rows_of`] it.
#[test]
#[ignore = "reads the user's programs; minutes of the whole processor"]
fn c4mesh_every_program_as_vertices() {
    use std::collections::BTreeMap;
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use crate::emit::validator::Validator;
    let step = std::env::var("LARP_SAME_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    const THREADS: [u64; 7] = [0, 1, 2, 17, 40, 77, 127];
    /// The seeds after [`SEEDS_AS_THEY_COME`], for a program with fewer than so many triangles drawn.
    const SEEDS: u64 = 24 + 160;
    const DRAWN: usize = 8;
    let programs = census();
    let programs: Vec<&[u8]> = programs.iter().map(Vec::as_slice).step_by(step).collect();
    let (next, sums) = (AtomicUsize::new(0), [const { AtomicUsize::new(0) }; 26]);
    let add = |n: usize, by: usize| sums[n].fetch_add(by, Relaxed);
    let (whys, faults) = (Mutex::new(BTreeMap::<String, Vec<String>>::new()), Mutex::new(Vec::new()));
    let (rows_file, rows) = (std::env::var_os("LARP_MESH_ROWS"), Mutex::new(String::new()));
    std::thread::scope(|s| {
        for _ in 0..14 {
            let work = || loop {
                thread_local!(static VALIDATOR: Rc<RefCell<Validator>> =
                    Rc::new(RefCell::new(Validator::load(Validator::default_path().as_deref()).expect("a validator"))));
                let validator = std::panic::AssertUnwindSafe(VALIDATOR.with(Rc::clone));
                let Some(&c) = programs.get(next.fetch_add(1, Relaxed)) else { break };
                let Ok(parsed) = crate::Container::parse(c) else { continue };
                let Ok(native) = crate::emit::translated_program(&parsed) else { continue };
                let crate::native::StageIo::Ms(ms) = &native.io else { continue };
                let name = blake3::hash(c).to_hex()[..16].to_owned();
                let drawn = u64::from(ms.threads.min(ms.max_primitives));
                // (The seed and the thread; whether it read at a buffer's edge; none: a run that did not end; then none for a triangle
                // that is culled.)
                type Want = ((u64, u64), bool, Option<Option<[BTreeMap<(u64, u64), u64>; 3]>>);
                // Both forms with `passes`. A read at a buffer's edge may give another dword where reads are joined
                // (`Module::widen` says when), and only then: with no joined reads (`exact`) that is a fault like any other.
                let compare = |passes: u32, exact: bool| {
                    let want: Rc<RefCell<Vec<Want>>> = Rc::default();
                    let size = |m: &Module| m.blocks.iter().map(|b| b.phis.len() + b.body.len()).sum::<usize>();
                    let sizes = Rc::new(Cell::new([0usize; 2]));
                    let said: Rc<RefCell<Vec<String>>> = Rc::default();
                    // Runs of the mesh program and of the vertex program that did not end, triangles left out as the group's counts are
                    // not one, triangles drawn.
                    let left: Rc<Cell<[usize; 4]>> = Rc::default();
                    // Triangles whose runs read at an edge, and corners of theirs that differ.
                    let edged: Rc<Cell<[usize; 2]>> = Rc::default();
                    let edges = edged.clone();
                    let (to, sized, says, out) = (want.clone(), sizes.clone(), said.clone(), left.clone());
                    let mesh: With = Box::new(move |m| {
                        sized.set([size(m), 0]);
                        // (One that stays a mesh program keeps its reads.)
                        let of = m.of_mesh().ok();
                        let becomes = of.is_some();
                        let (led, compared) = of.map(|of| (of.led, of.compared)).unwrap_or_default();
                        let mut n = [0; 4];
                        let as_they_come = (0..SEEDS_AS_THEY_COME).flat_map(|s| THREADS.map(|p| (s, p)));
                        for (seed, p) in as_they_come.chain((SEEDS_AS_THEY_COME..SEEDS).flat_map(|s| [0, 1, 5].map(|p| (s, p)))) {
                            if seed >= SEEDS_AS_THEY_COME && n[3] >= DRAWN {
                                break;
                            }
                            let p = p % drawn;
                            let of = |v: u64| written(m, seed, [v, 3 + seed, 0]);
                            LED.set(led.iter().map(|x| (x.0, None)).collect());
                            EDGE.set(false);
                            of(0);
                            let first = FIRSTS.take();
                            let whole = |c: [u64; 3]| c[0] != c[1] && c[1] != c[2] && c[2] != c[0];
                            let triangle = of(p);
                            let uneven = p >= LEAST.get();
                            // What is taken for the whole group's is what thread 0 has there.
                            let mut nth = HashMap::<u32, usize>::new();
                            for (i, own) in FIRSTS.take() {
                                let k = nth.entry(i).or_default();
                                let zeros = first.iter().filter(|x| x.0 == i).nth(*k);
                                *k += 1;
                                if becomes && !compared.contains(&i) && zeros.is_some_and(|x| x.1 != own) {
                                    says.borrow_mut().push(format!("seed {seed} thread {p}: first-lane read {i} is {own:x}, thread 0's {zeros:x?}"));
                                }
                            }
                            let ran = || match triangle?.0 {
                                c if whole(c) => Some(Some([of(c[0])?.1, of(c[1])?.1, of(c[2])?.1])),
                                _ => Some(None),
                            };
                            let ran = ran();
                            if uneven && matches!(ran, Some(Some(_))) {
                                n[2] += 1;
                                continue;
                            }
                            let edge = EDGE.get();
                            n[0] += usize::from(ran.is_none());
                            n[3] += usize::from(matches!(ran, Some(Some(_))) && !edge);
                            edges.set([edges.get()[0] + usize::from(edge && ran.is_some()), 0]);
                            to.borrow_mut().push(((seed, p), edge, ran));
                        }
                        out.set(n);
                        LED.take();
                        if !exact && std::env::var_os("LARP_MESH_ROWS").is_some() {
                            ROWS.set(rows_of(m));
                        }
                    });
                    let (from, sized, says, out) = (want.clone(), sizes.clone(), said.clone(), left.clone());
                    let position = Rc::new(Cell::new([0usize; 3]));
                    let counts = position.clone();
                    let picked = Rc::new(Cell::new([0usize; 2]));
                    let picks = picked.clone();
                    let edges = edged.clone();
                    let vertices: With = Box::new(move |m| {
                        if UNMESHED.get() != "a vertex program" {
                            return;
                        }
                        sized.set([sized.get()[0], size(m)]);
                        // A descriptor not marked is every lane's, of whatever group: the same index each time it is picked.
                        let mut first = HashMap::<(u64, u32), Vec<u64>>::new();
                        let mut alike = |seed: u64, who: [u64; 2]| {
                            let mut mine = HashMap::<u32, Vec<u64>>::new();
                            PICKS.take().into_iter().for_each(|(i, x)| mine.entry(i).or_default().push(x));
                            for (i, x) in mine {
                                let one = first.entry((seed, i)).or_default();
                                let mut c = picks.get();
                                c[usize::from(!one.is_empty())] += x.len();
                                picks.set(c);
                                if one.iter().zip(&x).any(|(a, b)| a != b) {
                                    says.borrow_mut().push(format!("seed {seed} group, vertex {who:?}: descriptor {i} is {x:x?}, not {one:x?}"));
                                }
                                if x.len() > one.len() {
                                    *one = x;
                                }
                            }
                        };
                        for &((seed, p), edge, ref want) in from.borrow().iter() {
                            let Some(want) = want else { continue };
                            for corner in 0..3 {
                                let at = [3 + seed, 3 * p + corner];
                                let Some((_, is)) = written(m, seed, [u64::MAX, at[0], at[1]]) else {
                                    let mut n = out.get();
                                    n[1] += 1;
                                    out.set(n);
                                    says.borrow_mut().push(format!("seed {seed} triangle {p} corner {corner}: does not end"));
                                    continue;
                                };
                                alike(seed, at);
                                let mut c = counts.get();
                                let same = match want {
                                    Some(w) => {
                                        c[0] += 1;
                                        c[2] += w[corner as usize].len();
                                        is == w[corner as usize]
                                    }
                                    None => {
                                        c[1] += 1;
                                        POSITION.set(is.keys().next().map(|k| k.0));
                                        let two = u64::from(2.0f32.to_bits());
                                        is.values().filter(|&&x| x == two).count() == 3 && is.len() == 4
                                    }
                                };
                                counts.set(c);
                                if !same && edge && !exact {
                                    edges.set([edges.get()[0], edges.get()[1] + 1]);
                                } else if !same {
                                    says.borrow_mut().push(format!("seed {seed} triangle {p} corner {corner}: {is:x?} for {want:x?}"));
                                }
                            }
                            // Another group's.
                            for at in [[9, 121], [70, 3 * p]] {
                                if written(m, seed, [u64::MAX, at[0], at[1]]).is_some() {
                                    alike(seed, at);
                                }
                            }
                        }
                        // No lane is asked for another's.
                        let effects = m.effects();
                        for i in m.blocks.iter().flat_map(|b| &b.body) {
                            if let Op::Call(f, _) = &m.insts[*i as usize].op
                                && effects[*f as usize] == Effect::Lanes
                            {
                                says.borrow_mut().push(format!("asks other lanes: {}", m.funcs[*f as usize].name));
                            }
                        }
                    });
                    let run = |passes: u32, with: With| {
                        PASSES.set(Some(passes));
                        WITH.set(Some(with));
                        let made = std::panic::catch_unwind(|| match crate::emit::translate(c) {
                            Ok(mut made) => (true, validator.borrow_mut().validate(&mut made.dxil).err()),
                            Err(_) => (false, None),
                        });
                        PASSES.set(None);
                        WITH.take();
                        made
                    };
                    UNMESHED.set("not asked");
                    GAVE.set([0; 2]);
                    let made = (run(passes, mesh), run(passes | opt::VERTEX, vertices));
                    (made, said, sizes, left, position, picked, edged)
                };
                POSITION.set(None);
                let (made, said, sizes, left, position, picked, edged) = compare(opt::ALL & !opt::MASKS, false);
                match made {
                    (Ok((true, before)), Ok((true, Some(e)))) if before.as_ref() != Some(&e) => {
                        faults.lock().unwrap().push(format!("{name}: the validator refuses it: {e}"));
                        continue;
                    }
                    (Ok((true, Some(before))), Ok((true, after))) => {
                        add(20, 1);
                        let too = if after.is_some() { "both forms" } else { "the mesh form alone" };
                        let what: String = before.replace('\n', " ").chars().take(100).collect();
                        whys.lock().unwrap().entry(format!("the validator refuses {too}: {what}")).or_default().push(name[..8].to_owned());
                    }
                    (Ok((true, None)), Ok((true, _))) => {}
                    (Ok((false, _)), Ok((false, _))) => continue,
                    _ => {
                        faults.lock().unwrap().push(format!("{name}: does not translate or run: {made:?}"));
                        continue;
                    }
                }
                add(0, 1);
                let why = UNMESHED.get();
                whys.lock().unwrap().entry(format!("{why}, {drawn} triangles")).or_default().push(name[..8].to_owned());
                if rows_file.is_some() {
                    use std::fmt::Write;
                    let at = POSITION.get().map_or_else(|| "-".to_owned(), |p| format!("{p:x}"));
                    let mut line = format!("{} {} {at}", &name[..12], if why == "a vertex program" { "v" } else { "m" });
                    ROWS.take().into_iter().for_each(|(element, x)| _ = write!(line, " {element:x}:{x:016x}"));
                    rows.lock().unwrap().push_str(&(line + "\n"));
                }
                if let Some(first) = said.borrow().first() {
                    faults.lock().unwrap().push(format!("{name}: {} differ, {first}", said.borrow().len()));
                }
                let [whole, culled, outputs] = position.get();
                [whole, culled, outputs].into_iter().enumerate().for_each(|(k, by)| _ = add(1 + k, by));
                if why == "a vertex program" {
                    let ([own, led, apart], [gave, kept]) = (LANES.get(), GAVE.get());
                    [sizes.get()[0], sizes.get()[1], own.min(1), own, apart.min(1), apart, picked.get()[1], led.min(1), led, gave, kept]
                        .into_iter()
                        .enumerate()
                        .for_each(|(k, by)| _ = add(4 + k, by));
                    let [mesh, vertex, uneven, triangles] = left.get();
                    [mesh, vertex, uneven, usize::from(triangles == 0), usize::from(triangles < DRAWN)]
                        .into_iter()
                        .enumerate()
                        .for_each(|(k, by)| _ = add(15 + k, by));
                    edged.get().into_iter().enumerate().for_each(|(k, by)| _ = add(21 + k, by));
                    if triangles == 0 {
                        let most = if mesh > culled / 3 { "most runs do not end" } else { "culled" };
                        whys.lock().unwrap().entry(format!("no triangle drawn, {most}")).or_default().push(name[..8].to_owned());
                    }
                }
                if edged.get()[1] > 0 {
                    let (made, said, _, _, position, _, edged) = compare(opt::ALL & !opt::MASKS & !opt::WIDE, true);
                    if !matches!(made, (Ok((true, _)), Ok((true, _)))) {
                        faults.lock().unwrap().push(format!("{name}: does not translate or run without joined reads"));
                    } else if let Some(first) = said.borrow().first() {
                        faults.lock().unwrap().push(format!("{name}: without joined reads: {} differ, {first}", said.borrow().len()));
                    }
                    [1, position.get()[0], edged.get()[0]].into_iter().enumerate().for_each(|(k, by)| _ = add(23 + k, by));
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap();
        }
    });
    if let Some(file) = &rows_file {
        std::fs::write(file, rows.into_inner().unwrap()).expect("written");
    }
    let n = |i: usize| sums[i].load(Relaxed);
    println!(
        "{} mesh programs; {} corners drawn alike with {} outputs, {} culled; instructions {} -> {} ({:.0} %)",
        n(0), n(1), n(3), n(2), n(4), n(5), 100.0 * n(5) as f64 / n(4).max(1) as f64
    );
    println!(
        "{} programs had {} first-lane reads; {} programs have {} descriptors marked as not every lane's; {} picks of others the same in all groups",
        n(6), n(7), n(8), n(9), n(10)
    );
    println!("{} programs have {} first-lane reads that are thread 0's; {} runs got it, {} kept their own", n(11), n(12), n(13), n(14));
    println!(
        "did not end: {} runs of mesh programs, {} of vertex programs; {} triangles left out, their group's counts not one; {} programs had none drawn, {} fewer than {DRAWN}; the validator refuses {} mesh programs",
        n(15), n(16), n(17), n(18), n(19), n(20)
    );
    println!(
        "reads just before a buffer in {} triangles' runs: {} corners differ; the {} programs again without joined reads: {} corners drawn alike, {} triangles' runs with such reads",
        n(21), n(22), n(23), n(24), n(25)
    );
    for (why, of) in whys.into_inner().unwrap() {
        let most = if why.starts_with("a vertex program") { 12 } else { 200 };
        println!("{} programs: {why}: {}", of.len(), of[..of.len().min(most)].join(" "));
    }
    let faults = faults.into_inner().unwrap();
    println!("{} programs differ", faults.len());
    let mut kinds = BTreeMap::<String, Vec<&str>>::new();
    for fault in &faults {
        let (name, what) = fault.split_once(": ").unwrap_or((fault.as_str(), ""));
        kinds.entry(what.chars().filter(|c| !c.is_ascii_digit()).take(60).collect()).or_default().push(name);
    }
    for (what, of) in &kinds {
        println!("  {} programs: {what}: {}", of.len(), of[..of.len().min(6)].join(" "));
    }
    assert!(faults.is_empty(), "{:#?}", &faults[..faults.len().min(12)]);
    assert!(n(1) > 1000, "the runs tell nothing");
}

/// C3LIGHT: a program of `emit/by_hash/sway.rs` writes everything the title's does, but for the previous position, which is what
/// the title's works out when its present time and wind are the last frame's: to the bit, for every vertex met. Of the containers in
/// `LARP_CENSUS_DIR`.
///
/// All three forms have the stretch twice and so make the same reads, from which this harness makes its numbers; whether the
/// host's word is 0 is one of those numbers.
#[test]
#[ignore = "reads the user's programs"]
fn c3light_the_previous_position_has_the_last_frame_s_sway() {
    use std::collections::BTreeSet;
    use std::rc::Rc;
    use crate::emit::by_hash::sway::EARLIER;
    use crate::emit::validator::Validator;
    type Outputs = Vec<Option<std::collections::BTreeMap<(u64, u64), u64>>>;
    let mut validator = Validator::load(Validator::default_path().as_deref()).expect("a validator");
    let (mut programs, mut refused) = (0, BTreeSet::new());
    for c in census() {
        let Ok(parsed) = crate::Container::parse(&c) else { continue };
        let Ok(native) = crate::emit::translated_program(&parsed) else { continue };
        if native.layout.last().is_none_or(|e| e.root != crate::RootType::Other(crate::emit::USER_LEAF_SWAY)) {
            continue;
        }
        let name = blake3::hash(&c).to_hex()[..16].to_owned();
        let mut form = |earlier: [bool; 2]| {
            let out: Rc<RefCell<Outputs>> = Rc::default();
            let to = out.clone();
            EARLIER.set(earlier);
            PASSES.set(Some(opt::ALL & !opt::MASKS));
            let with: With = Box::new(move |m| {
                for seed in 0..SEEDS_AS_THEY_COME + 40 {
                    for vertex in [0, 1, 2, 5, 17] {
                        let did = written(m, seed, [vertex, 3 + seed, 0]).map(|w| w.1);
                        to.borrow_mut().push(did);
                    }
                }
            });
            WITH.set(Some(with));
            let made = crate::emit::translate(&c);
            WITH.take();
            PASSES.set(None);
            EARLIER.set([true, false]);
            let mut made = made.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(made.user_data.iter().any(|u| u.root == crate::RootType::Other(crate::emit::USER_LEAF_SWAY)), "{name}");
            if let Err(e) = validator.validate(&mut made.dxil) {
                refused.insert(e);
            }
            out.take()
        };
        let (title, ours, last) = (form([false, false]), form([true, false]), form([true, true]));
        let (mut with, mut without, mut elements) = (0, 0, BTreeSet::new());
        for ((title, ours), last) in title.iter().zip(&ours).zip(&last) {
            let (Some(title), Some(ours), Some(last)) = (title, ours, last) else { continue };
            assert!(title.keys().eq(ours.keys()), "{name}: other outputs");
            // (A read just before a buffer's start may be joined with another in one form alone; none of these has one.)
            let changed: Vec<_> = title.iter().filter(|(k, x)| ours[*k] != **x).map(|(k, _)| *k).collect();
            without += usize::from(changed.is_empty());
            with += usize::from(!changed.is_empty());
            for k in changed {
                assert_eq!(Some(&ours[&k]), last.get(&k), "{name}: element {:x} column {} is not the last frame's", k.0, k.1);
                elements.insert(k.0);
            }
        }
        println!("{name}: {with} vertices with another previous position, {without} as the title's, element {elements:x?}");
        assert!(with > 0 && elements.len() == 1, "{name}: {with} vertices, elements {elements:x?}");
        programs += 1;
    }
    assert!(programs >= 20 && refused.is_empty(), "{programs} programs; the validator says {refused:?}");
}

/// A module of one block, with the calls the passes know.
struct Made {
    m: Module,
    b: usize,
}

impl Made {
    fn new() -> Self {
        let mut m = Module::default();
        let b = m.new_block();
        Made { m, b }
    }
    fn op(&mut self, name: &str, attr: Attr, ret: Ty, args: &[V]) -> V {
        let params = args.iter().map(|&a| self.m.type_of(a)).collect();
        let fty = self.m.func_ty(ret, params);
        self.m.ptr(fty);
        let f = self.m.function(&format!("dx.op.{name}"), fty, Some(attr), false);
        self.m.call(self.b, f, args.to_vec())
    }
    /// A number nothing is known of.
    fn any(&mut self, n: u32) -> V {
        let (code, n) = (self.m.i32(12), self.m.i32(n));
        let i32t = self.m.int(32);
        self.op("tertiary.i32", Attr::ReadNone, i32t, &[code, n])
    }
    fn heap(&mut self) -> V {
        let (code, slot, no) = (self.m.i32(218), self.m.i32(1), self.m.bool(false));
        let i32t = self.m.int(32);
        let t = self.m.named_struct("dx.types.Handle", vec![i32t]);
        self.op("createHandleFromHeap", Attr::ReadNone, t, &[code, slot, no, no])
    }
    fn clamp(&mut self, x: V) -> V {
        let (code, limit) = (self.m.i32(40), self.m.i32(OFFSET_LIMIT));
        let i32t = self.m.int(32);
        self.op("binary.i32", Attr::ReadNone, i32t, &[code, x, limit])
    }
    /// The dword at `at`, clamped as `Shader::op` does, stored where a run shows it.
    fn read(&mut self, h: V, at: V) -> V {
        let at = self.clamp(at);
        let (f, i32t) = (self.m.float(), self.m.int(32));
        let res = self.m.named_struct("dx.types.ResRet.f32", vec![f, f, f, f, i32t]);
        let (code, none, one, four) = (self.m.i32(139), self.m.undef(i32t), self.m.i8(1), self.m.i32(4));
        let r = self.op("rawBufferLoad.f32", Attr::ReadOnly, res, &[code, h, at, none, one, four]);
        self.m.extract(self.b, r, 0)
    }
    fn show(&mut self, x: V) {
        let (code, void) = (self.m.i32(5), self.m.void());
        self.op("storeOutput.f32", Attr::NoUnwind, void, &[code, x]);
    }
    /// The dwords at `base` and each of `ks`, read one after the other and then shown.
    fn reads(&mut self, h: V, base: V, ks: &[i32]) {
        let mut all = Vec::new();
        for &k in ks {
            let k = self.m.i32(k as u32);
            let at = self.m.bin(self.b, Bin::Add, base, k);
            all.push(self.read(h, at));
        }
        all.into_iter().for_each(|x| self.show(x));
    }
    /// How many raw reads and clamps are left, after every pass; the runs before and after do
    /// the same.
    fn left(mut self) -> [usize; 2] {
        self.m.terminate(self.b, Term::Ret);
        let before: Vec<Run> = (0..200).map(|s| Lane::new(&self.m, s, true).run()).collect();
        self.m.optimise(opt::ALL);
        for (s, a) in before.iter().enumerate() {
            assert_eq!(differ(a, &Lane::new(&self.m, s as u64, true).run()), None, "seed {s}");
        }
        let calls = |name: &str| {
            let f = |&i: &u32| matches!(&self.m.insts[i as usize].op, Op::Call(f, _) if self.m.funcs[*f as usize].name.contains(name));
            self.m.blocks[0].body.iter().filter(|i| f(i)).count()
        };
        [calls("rawBufferLoad"), calls("binary")]
    }
}

#[test]
fn reads_side_by_side_are_one_and_bounds_that_never_act_go() {
    // Four dwords at an index of at most 255 records of 48 bytes, out of order; a fifth 16 on.
    let mut t = Made::new();
    let h = t.heap();
    let (any, few, size) = (t.any(1), t.m.i32(255), t.m.i32(48));
    let index = t.m.bin(t.b, Bin::And, any, few);
    let base = t.m.bin(t.b, Bin::Mul, index, size);
    t.reads(h, base, &[8, 0, 4, 12, 16]);
    assert_eq!(t.left(), [2, 0]);
    // The same at any index: one read, and its bound stays. A record before the first (the
    // numbers of the runs hold some) reads zeros either way.
    let mut t = Made::new();
    let h = t.heap();
    let (any, four) = (t.any(1), t.m.i32(4));
    let base = t.m.bin(t.b, Bin::Shl, any, four);
    t.reads(h, base, &[0, 4, 12]);
    assert_eq!(t.left(), [1, 1]);
    // The dword before and the dword at: at 0 the first is outside and the second is not.
    let mut t = Made::new();
    let h = t.heap();
    let (any, four) = (t.any(1), t.m.i32(4));
    let base = t.m.bin(t.b, Bin::Shl, any, four);
    t.reads(h, base, &[-4, 0]);
    assert_eq!(t.left()[0], 2);
}

#[test]
fn a_store_keeps_reads_apart() {
    let mut t = Made::new();
    let h = t.heap();
    let mut all = Vec::new();
    for k in [0u32, 4, 8, 12] {
        let at = t.m.i32(k);
        all.push(t.read(h, at));
        if k == 4 {
            let i32t = t.m.int(32);
            let (code, at, none, void) = (t.m.i32(140), t.m.i32(8), t.m.undef(i32t), t.m.void());
            t.op("rawBufferStore.f32", Attr::NoUnwind, void, &[code, h, at, none, all[1]]);
        }
    }
    all.into_iter().for_each(|x| t.show(x));
    assert_eq!(t.left(), [2, 0]);
}

/// The two forms of `f16_bits` (lower.rs), over every float.
#[test]
#[ignore = "every float there is, twice: half a minute of the whole processor"]
fn the_short_half_is_the_long_one() {
    let long = |x: u32, rtz: bool| -> u32 {
        let sign = x >> 16 & 0x8000;
        let a = x & 0x7FFF_FFFF;
        let rebased = a.wrapping_sub(0x3800_0000);
        let normal = if rtz { rebased >> 13 } else { rebased.wrapping_add(0xFFF).wrapping_add(rebased >> 13 & 1) >> 13 };
        let normal = if normal >= 0x7C00 { if rtz { 0x7BFF } else { 0x7C00 } } else { normal };
        let normal = if a == 0x7F80_0000 { 0x7C00 } else { normal };
        let e = a >> 23;
        let s = 126u32.wrapping_sub(e).min(31);
        let mant = if e == 0 { 0 } else { a & 0x7F_FFFF | 0x80_0000 };
        let q = mant >> s;
        let den = if rtz {
            q
        } else {
            let s1 = s.wrapping_sub(1) & 31;
            let half = mant >> s1 & 1;
            let rest = u32::from(mant & (1u32 << s1).wrapping_sub(1) != 0);
            q + (half & (rest | q & 1))
        };
        let r = if a < 0x3880_0000 { den } else { normal };
        let r = if a > 0x7F80_0000 { a >> 13 & 0x3FF | 0x7E00 } else { r };
        r | sign
    };
    let short = |x: u32, rtz: bool| -> u32 {
        let a = x & 0x7FFF_FFFF;
        let cut = a >> 13;
        let size = f32::from_bits(a);
        let r = if rtz {
            let normal = cut.wrapping_sub(0x1C000).min(0x7BFF);
            let r = if a < 0x3880_0000 { (size * 16_777_216.0) as u32 } else { normal };
            if a == 0x7F80_0000 { 0x7C00 } else { r }
        } else {
            let e = (a & 0x7F80_0000).max(0x3880_0000);
            let m = e.wrapping_add(13 << 23);
            let sum = (size + f32::from_bits(m)).to_bits();
            sum.wrapping_sub(m).wrapping_add(e >> 13).wrapping_sub(0x1C400).min(0x7C00)
        };
        let r = if a > 0x7F80_0000 { cut & 0x3FF | 0x7E00 } else { r };
        r | x >> 16 & 0x8000
    };
    std::thread::scope(|s| {
        for part in 0..16u32 {
            s.spawn(move || {
                for low in 0..1u32 << 28 {
                    let x = part << 28 | low;
                    for rtz in [false, true] {
                        assert_eq!(long(x, rtz), short(x, rtz), "{x:#x} toward zero: {rtz}");
                    }
                }
            });
        }
    });
}

/// C4SECOND: a loop of four rounds: its header, the block that runs in every other round, and those both go to: the end of
/// a round, and what comes after the loop.
#[derive(Clone, Copy)]
struct Round {
    header: usize,
    arm: usize,
    latch: usize,
    after: usize,
}

impl Made {
    /// A loop from where the module is (`maybe`: or past it, by a number nothing is known of), which goes on in its header.
    fn enter(&mut self, maybe: bool) -> Round {
        let [header, arm, latch, after] = [(); 4].map(|()| self.m.new_block());
        let (from, zero, one, four) = (self.b, self.m.i32(0), self.m.i32(1), self.m.i32(4));
        let into = if maybe {
            let any = self.any(900);
            let some = self.m.cmp(from, pred::NE, any, zero);
            Term::CondBr(some, header, after)
        } else {
            Term::Br(header)
        };
        self.m.terminate(from, into);
        let i32t = self.m.int(32);
        let round = self.m.phi(header, i32t);
        let odd = self.m.bin(header, Bin::And, round, one);
        let even = self.m.cmp(header, pred::EQ, odd, zero);
        self.m.terminate(header, Term::CondBr(even, arm, latch));
        self.m.terminate(arm, Term::Br(latch));
        let next = self.m.bin(latch, Bin::Add, round, one);
        let again = self.m.cmp(latch, pred::ULT, next, four);
        self.m.terminate(latch, Term::CondBr(again, header, after));
        self.m.set_phi(round, vec![(zero, from), (next, latch)]);
        self.b = header;
        Round { header, arm, latch, after }
    }

    /// An operation of one number: 13 the sine, 83 the derivative across.
    fn unary(&mut self, code: u32, x: V) -> V {
        let (code, f) = (self.m.i32(code), self.m.float());
        self.op("unary.f32", Attr::ReadNone, f, &[code, x])
    }

    /// The first number of a row of a constant buffer.
    fn row(&mut self, h: V, row: u32) -> V {
        let f = self.m.float();
        let four = self.m.named_struct("dx.types.CBufRet.f32", vec![f; 4]);
        let (code, row) = (self.m.i32(59), self.m.i32(row));
        let r = self.op("cbufferLoadLegacy.f32", Attr::ReadOnly, four, &[code, h, row]);
        self.m.extract(self.b, r, 0)
    }

    /// The handle of the view bound at `slot` of `space`, of `class`.
    fn bound(&mut self, slot: u32, space: u32, class: u32) -> V {
        let (i32t, i8t) = (self.m.int(32), self.m.int(8));
        let t = self.m.named_struct("dx.types.Handle", vec![i32t]);
        let bind = self.m.named_struct("dx.types.ResBind", vec![i32t, i32t, i32t, i8t]);
        let (slot, space, class) = (self.m.i32(slot), self.m.i32(space), self.m.i8(class as u8));
        let bind = self.m.aggregate(bind, &[slot, slot, space, class]);
        let (code, no) = (self.m.i32(217), self.m.bool(false));
        let h = self.op("createHandleFromBinding", Attr::ReadNone, t, &[code, bind, slot, no]);
        self.annotated(h)
    }

    fn annotated(&mut self, h: V) -> V {
        let (code, t) = (self.m.i32(216), self.m.type_of(h));
        self.op("annotateHandle", Attr::ReadNone, t, &[code, h])
    }

    /// The view at `byte` of the table the user-data dword `user` names in `lists`: its handle.
    fn view(&mut self, lists: V, user: V, byte: u32) -> V {
        let (byte, five, two, i32t) = (self.m.i32(byte), self.m.i32(5), self.m.i32(2), self.m.int(32));
        let at = self.m.bin(self.b, Bin::Add, user, byte);
        let at = self.m.bin(self.b, Bin::LShr, at, five);
        let at = self.m.bin(self.b, Bin::Shl, at, two);
        let slot = self.read(lists, at);
        let slot = self.m.cast(self.b, Cast::Bitcast, slot, i32t);
        let (code, no, t) = (self.m.i32(218), self.m.bool(false), self.m.type_of(lists));
        let h = self.op("createHandleFromHeap", Attr::ReadNone, t, &[code, slot, no, no]);
        self.annotated(h)
    }

    /// The first user-data dword, as a number.
    fn user(&mut self) -> V {
        let h = self.bound(0, 0, 2);
        let (x, i32t) = (self.row(h, 1), self.m.int(32));
        self.m.cast(self.b, Cast::Bitcast, x, i32t)
    }

    /// The module with the loops' pass; it does what it did.
    fn hoisted(self) -> Module {
        self.passed(opt::KNOWN & !opt::STEPS)
    }

    fn passed(mut self, passes: u32) -> Module {
        self.m.terminate(self.b, Term::Ret);
        let before: Vec<Run> = (0..200).map(|s| Lane::new(&self.m, s, true).run()).collect();
        assert!(before.iter().all(|r| r.ended));
        self.m.optimise(passes);
        for (s, a) in before.iter().enumerate() {
            assert_eq!(differ(a, &Lane::new(&self.m, s as u64, true).run()), None, "seed {s}");
        }
        self.m
    }
}

/// The blocks that hold calls of `name` whose first operand is `code`.
fn homes(m: &Module, name: &str, code: i64) -> Vec<usize> {
    let is = |&i: &u32| {
        matches!(&m.insts[i as usize].op, Op::Call(f, args) if m.funcs[*f as usize].name.contains(name) && m.int_value(args[0]) == Some(code))
    };
    (0..m.blocks.len()).flat_map(|b| m.blocks[b].body.iter().filter(|i| is(i)).map(move |_| b)).collect()
}

#[test]
fn c4second_what_is_the_same_each_round_is_made_once_before_the_loop() {
    let mut t = Made::new();
    let h = t.heap();
    let r = t.enter(false);
    // In the header, which runs whenever the loop is entered: a read and its derivative.
    let at = t.m.i32(16);
    let x = t.read(h, at);
    let across = t.unary(83, x);
    t.show(across);
    // In a block of some rounds: another read, which stays; constants and their sine, which leave; their derivative, which
    // stays (the neighbours may not come there).
    t.b = r.arm;
    let at = t.m.i32(64);
    let y = t.read(h, at);
    let c = t.row(h, 2);
    let (sine, across) = (t.unary(13, c), t.unary(83, c));
    [y, sine, across].into_iter().for_each(|v| t.show(v));
    t.b = r.after;
    let m = t.hoisted();
    assert_eq!(m.loop_count(), 1);
    assert_eq!(homes(&m, "rawBufferLoad", 139), [0, r.arm]);
    assert_eq!(homes(&m, "cbufferLoadLegacy", 59), [0]);
    assert_eq!(homes(&m, "unary", 13), [0]);
    assert_eq!(homes(&m, "unary", 83), [0, r.arm]);
}

/// A loop whose header ends in a branch: in the block of some rounds a read through one view of a table, in the one at the end
/// of every round a read through another and one at a place that changes. `store`: and a store to a buffer.
fn march(store: bool) -> (Made, Round) {
    let mut t = Made::new();
    let (user, lists) = (t.user(), t.bound(u32::from(SLOT_TABLES), ROOT_CBV_SPACE, 0));
    let r = t.enter(false);
    let at = t.m.i32(16);
    for (block, byte) in [(r.arm, 64), (r.latch, 256)] {
        t.b = block;
        let h = t.view(lists, user, byte);
        let x = t.read(h, at);
        t.show(x);
        if block == r.latch {
            let round = V::Inst(t.m.blocks[r.header].phis[0]);
            let y = t.read(h, round);
            t.show(y);
        }
        if store {
            let i32t = t.m.int(32);
            let (code, none, void) = (t.m.i32(140), t.m.undef(i32t), t.m.void());
            t.op("rawBufferStore.f32", Attr::NoUnwind, void, &[code, h, at, none, x]);
        }
    }
    t.b = r.after;
    (t, r)
}

#[test]
fn c4steps_what_every_step_reads_through_a_table_leaves_its_loop() {
    // Without the pass nothing does: no block behind the header surely runs, and the lists' places are no literals.
    let (t, r) = march(false);
    let m = t.hoisted();
    assert_eq!(homes(&m, "rawBufferLoad", 139), [r.arm, r.arm, r.latch, r.latch, r.latch]);
    assert_eq!(homes(&m, "createHandleFromHeap", 218), [r.arm, r.latch]);
    // With it both lists' reads do, and the view and the read of every round; not those of some rounds, nor the read at a place
    // that changes.
    let (t, r) = march(false);
    let m = t.passed(opt::KNOWN);
    assert_eq!(homes(&m, "rawBufferLoad", 139), [0, 0, 0, r.arm, r.latch]);
    assert_eq!(homes(&m, "createHandleFromHeap", 218), [0, r.arm]);
    // A program that stores to a buffer may change what a view of the heap shows, but not our lists.
    let (t, r) = march(true);
    let m = t.passed(opt::KNOWN);
    assert_eq!(homes(&m, "rawBufferLoad", 139), [0, 0, r.arm, r.latch, r.latch]);
    assert_eq!(homes(&m, "createHandleFromHeap", 218), [0, r.arm]);
}

#[test]
fn c4second_a_loop_that_may_be_passed_by_gets_a_block_before_it() {
    let mut t = Made::new();
    let h = t.heap();
    let r = t.enter(true);
    let at = t.m.i32(16);
    let x = t.read(h, at);
    t.show(x);
    t.b = r.after;
    let blocks = t.m.blocks.len();
    let m = t.hoisted();
    // (Not where the loop is passed by: the read runs only on the way in.)
    assert_eq!(homes(&m, "rawBufferLoad", 139), [blocks]);
    assert!(matches!(m.blocks[blocks].term, Some(Term::Br(to)) if to == r.header));
    assert!(matches!(m.blocks[0].term, Some(Term::CondBr(_, to, past)) if to == blocks && past == r.after));
}

#[test]
fn c4second_a_store_or_a_kill_keeps_a_read_in_its_loop() {
    // The program stores to a buffer: the read may give another number the next round.
    let mut t = Made::new();
    let h = t.heap();
    let r = t.enter(false);
    let at = t.m.i32(16);
    let x = t.read(h, at);
    t.show(x);
    let i32t = t.m.int(32);
    let (code, none, void) = (t.m.i32(140), t.m.undef(i32t), t.m.void());
    t.op("rawBufferStore.f32", Attr::NoUnwind, void, &[code, h, at, none, x]);
    t.b = r.after;
    assert_eq!(homes(&t.hoisted(), "rawBufferLoad", 139), [r.header]);
    // Behind a kill not every lane that entered comes to the read; a row of constants is there for each.
    let mut t = Made::new();
    let h = t.heap();
    let r = t.enter(false);
    let (code, yes, void) = (t.m.i32(82), t.m.bool(true), t.m.void());
    t.op("discard", Attr::NoUnwind, void, &[code, yes]);
    let at = t.m.i32(16);
    let (x, c) = (t.read(h, at), t.row(h, 1));
    [x, c].into_iter().for_each(|v| t.show(v));
    t.b = r.after;
    let m = t.hoisted();
    assert_eq!(homes(&m, "rawBufferLoad", 139), [r.header]);
    assert_eq!(homes(&m, "cbufferLoadLegacy", 59), [0]);
}

#[test]
fn c4second_what_two_loops_have_the_same_leaves_both() {
    let mut t = Made::new();
    let h = t.heap();
    let outer = t.enter(false);
    // The inner one stands in the block of some rounds: its read leaves it alone, its constants both.
    t.b = outer.arm;
    let inner = t.enter(false);
    let at = t.m.i32(16);
    let (x, c) = (t.read(h, at), t.row(h, 1));
    [x, c].into_iter().for_each(|v| t.show(v));
    t.m.terminate(inner.after, Term::Br(outer.latch));
    t.b = outer.after;
    let m = t.hoisted();
    assert_eq!(m.loop_count(), 2);
    assert_eq!(homes(&m, "rawBufferLoad", 139), [outer.arm]);
    assert_eq!(homes(&m, "cbufferLoadLegacy", 59), [0]);
}

#[test]
fn c4whole_a_half_widened_again_is_the_float_it_was() {
    let mut t = Made::new();
    let (f, i) = (t.m.float(), t.m.int(32));
    let (a, b, c) = [t.any(1), t.any(2), t.any(3)].map(|x| t.m.cast(t.b, Cast::Bitcast, x, f)).into();
    let narrow = |t: &mut Made, x: V, nearest: bool| {
        let (mad, cut, by) = (t.m.i32(46), t.m.i32(130), t.m.f32(super::whole::HALF_BIT.to_bits()));
        let x = if nearest { t.op("tertiary.f32", Attr::ReadNone, f, &[mad, x, by, x]) } else { x };
        t.op("legacyF32ToF16", Attr::ReadNone, i, &[cut, x])
    };
    let widen = |t: &mut Made, x: V| {
        let code = t.m.i32(131);
        let x = t.op("legacyF16ToF32", Attr::ReadNone, f, &[code, x]);
        t.show(x);
    };
    // Two halves in a dword, both taken out again; the high one beside another low one, taken out too.
    let (sixteen, low) = (t.m.i32(16), t.m.i32(0xFFFF));
    let halves = [narrow(&mut t, a, true), narrow(&mut t, b, true), narrow(&mut t, c, false)];
    let up = t.m.bin(t.b, Bin::Shl, halves[1], sixteen);
    let both = t.m.bin(t.b, Bin::Or, halves[0], up);
    let first = t.m.bin(t.b, Bin::And, both, low);
    let second = t.m.bin(t.b, Bin::LShr, both, sixteen);
    widen(&mut t, first);
    widen(&mut t, second);
    // Cut toward zero, or with bits of something else over it: as they were.
    widen(&mut t, halves[2]);
    let any = t.any(4);
    let mixed = t.m.bin(t.b, Bin::Or, halves[0], any);
    widen(&mut t, mixed);
    t.m.terminate(t.b, Term::Ret);
    t.m.optimise(opt::ALL | opt::WHOLE);
    let shown: Vec<V> = t.m.blocks[0].body.iter().filter_map(|&i| match &t.m.insts[i as usize].op {
        Op::Call(f, args) if t.m.funcs[*f as usize].name.contains("storeOutput") => args.get(1).copied(),
        _ => None,
    }).collect();
    let widened = |v: V| matches!(v, V::Inst(i) if matches!(&t.m.insts[i as usize].op, Op::Call(f, _) if t.m.funcs[*f as usize].name.contains("F16ToF32")));
    assert_eq!((shown[..2].to_vec(), shown[2..].iter().map(|&v| widened(v)).collect::<Vec<_>>()), (vec![a, b], vec![true, true]));
}

/// C4STEPS: the programs of the folder `LARP_SHOW` (`*.dxbc`) translated beside them, `<name>.dxil`, and with the passes
/// `LARP_SAME_SECOND` as well, `<name>.second.dxil`: to be read with `dxc -dumpbin`. Microsoft's validator takes both.
#[test]
#[ignore = "writes the translations of a folder's programs"]
fn c4steps_translations_to_read() {
    crate::emit::set_host_max_wave(32);
    let dir = std::path::PathBuf::from(std::env::var_os("LARP_SHOW").expect("LARP_SHOW"));
    let asked = std::env::var("LARP_SAME_SECOND").unwrap_or_default();
    let passes = asked.split('+').filter_map(crate::emit::second_pass).fold(0, |all, p| all | p);
    let mut validator = crate::emit::validator::Validator::load(crate::emit::validator::Validator::default_path().as_deref()).expect("a validator");
    let mut refused = Vec::new();
    for file in std::fs::read_dir(&dir).expect("the folder") {
        let path = file.expect("a file").path();
        if path.extension().is_none_or(|e| e != "dxbc") {
            continue;
        }
        let container = std::fs::read(&path).expect("a program");
        let first = crate::emit::translate(&container).expect("a translation");
        let second = crate::emit::translate_second(&container, passes).expect("a second form");
        std::fs::write(path.with_extension("dxil"), &first.dxil).expect("written");
        std::fs::write(path.with_extension("second.dxil"), &second.dxil).expect("written");
        // (Written first, and all of them: one the validator refuses is the one to read.)
        for (what, s) in [("first", &first), ("second", &second)] {
            if let Err(e) = validator.validate(&mut s.dxil.clone()) {
                refused.push(format!("{} {what}: {e}", path.display()));
            }
        }
        println!(
            "programs: {} {} bytes, second {}; meetings made and left out {:?}, {:?}",
            path.display(), first.dxil.len(), second.dxil.len(), first.lds_meetings, second.lds_meetings
        );
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

/// C4MEETS: the user's programs whose console waves run as two halves that meet around their group memory, by the
/// meetings left (`lower::meetings::lds_left_out`): first form, second form with `opt::MEETS`, which Microsoft's validator takes.
#[test]
#[ignore = "reads the user's programs"]
fn c4meets_the_programs_that_meet() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use crate::emit::validator::Validator;
    crate::emit::set_host_max_wave(32);
    let programs = census();
    let next = AtomicUsize::new(0);
    let all = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..14 {
            let work = || {
                let mut validator = Validator::load(Validator::default_path().as_deref()).expect("a validator");
                while let Some(c) = programs.get(next.fetch_add(1, Relaxed)) {
                    let Ok(first) = crate::emit::translate(c) else { continue };
                    if first.lds_meetings == [0; 2] {
                        continue;
                    }
                    let second = crate::emit::translate_second(c, opt::MEETS).expect("a second form");
                    let [a, b] = [first.lds_meetings, second.lds_meetings];
                    assert_eq!(a[0] + a[1], b[0] + b[1]);
                    assert_eq!(a == b, first.dxil == second.dxil);
                    if a != b {
                        validator.validate(&mut second.dxil.clone()).expect("valid");
                    }
                    all.lock().unwrap().push((b[0], a[0], blake3::hash(c).to_hex()[..16].to_owned()));
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap();
        }
    });
    let mut all = all.into_inner().unwrap();
    all.sort_unstable_by(|a, b| b.cmp(a));
    let sum = |f: fn(&(u32, u32, String)) -> u32| all.iter().map(|x| f(x) as usize).sum::<usize>();
    let fewer = all.iter().filter(|x| x.0 < x.1).count();
    println!("programs that meet: {}, {fewer} of them less often now; meetings in them {} -> {}", all.len(), sum(|x| x.1), sum(|x| x.0));
    all.iter().for_each(|(now, was, name)| println!("meets {name} {was} -> {now}"));
    assert!(fewer > 0);
}

/// C4SECOND: the second form of the user's programs (`emit::translate_second` with every pass): each translates where the
/// first does, passes Microsoft's validator, and fits the root signature; what it comes to is printed.
#[test]
#[ignore = "reads the user's programs; minutes of the whole processor"]
fn c4second_every_program_has_a_sound_second_form() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use crate::emit::validator::Validator;
    let step = std::env::var("LARP_SAME_STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    // (`LARP_SAME_SECOND`: the passes, as `LARP_SECOND_FORM` names them.)
    let asked = std::env::var("LARP_SAME_SECOND").unwrap_or_else(|_| "all+fast+short+counts".to_owned());
    let all = asked.split('+').fold(0, |all, word| all | crate::emit::second_pass(word).expect("a pass"));
    // (What the card runs, as `larp-gpu` says it.)
    crate::emit::set_host_max_wave(32);
    let programs = census();
    let programs: Vec<&[u8]> = programs.iter().map(Vec::as_slice).step_by(step).collect();
    let (next, sums) = (AtomicUsize::new(0), [const { AtomicUsize::new(0) }; 17]);
    let add = |n: usize, by: usize| sums[n].fetch_add(by, Relaxed);
    let faults = std::sync::Mutex::new(Vec::new());
    // Mesh programs by what became of their counts, and by what they declare: threads, vertices, primitives.
    let meshes = std::sync::Mutex::new(std::collections::BTreeMap::<String, usize>::new());
    std::thread::scope(|s| {
        for _ in 0..14 {
            let work = || {
                let mut validator = Validator::load(Validator::default_path().as_deref()).expect("a validator");
                loop {
                    let Some(&c) = programs.get(next.fetch_add(1, Relaxed)) else { break };
                    let name = blake3::hash(c).to_hex();
                    let Ok(first) = crate::emit::translate(c) else {
                        add(0, 1);
                        continue;
                    };
                    let fault = |what: String| faults.lock().unwrap().push(format!("{}: {what}", &name[..16]));
                    crate::emit::meshexact::OUTCOME.set("");
                    let second = match crate::emit::translate_second(c, all) {
                        Ok(second) => second,
                        Err(e) => {
                            fault(format!("no second form: {e}"));
                            continue;
                        }
                    };
                    let outcome = crate::emit::meshexact::OUTCOME.get();
                    if let Some(declared) = crate::emit::meshexact::DECLARED.get().filter(|_| !outcome.is_empty()) {
                        let mut all = meshes.lock().unwrap();
                        *all.entry(format!("counts: {outcome}")).or_default() += 1;
                        *all.entry(format!("declared: {declared:?}")).or_default() += 1;
                    }
                    add(1, 1);
                    add(2, usize::from(first.dxil != second.dxil));
                    // (What it says of the first form it may say of the second; `LARP_DXIL` names one of today's.)
                    let says = [&first, &second].map(|s| validator.validate(&mut s.dxil.clone()).err());
                    add(12, usize::from(says[0].is_some()));
                    if let [None, Some(e)] = says {
                        fault(e);
                    }
                    if crate::emit::translate(c).ok().as_ref() != Some(&first) {
                        fault("the first form is another one after the second".to_owned());
                    }
                    // Alone, each pass: how many programs it changes.
                    for (n, word) in [(3, "loops"), (4, "zeros"), (5, "roots"), (15, "fast"), (16, "short")] {
                        let alone = crate::emit::translate_second(c, crate::emit::second_pass(word).unwrap());
                        add(n, usize::from(alone.is_ok_and(|a| a.dxil != first.dxil)));
                    }
                    add(6, usize::from(!second.rooted.is_empty()));
                    let lists = second.rooted.iter().filter(|r| r.1 == crate::emit::WHOLE_LIST).count();
                    add(7, second.rooted.len() - lists);
                    add(13, lists);
                    // (Programs that still read a word or a shift from memory.)
                    add(14, usize::from(second.root_srvs.contains(&SLOT_TABLES) || second.root_srvs.contains(&SLOT_SHIFTS)));
                    add(8, first.dxil.len());
                    add(9, second.dxil.len());
                    let reads = first.constant_reads.iter().filter(|r| second.rooted.contains(&(r.0, r.1 / 8)));
                    // (A view read at a place the program computes may be read past what a root constant buffer shows.)
                    add(10, reads.clone().filter(|r| r.3 > 0).count());
                    add(11, reads.filter(|r| r.2 > 1 << 16).count());
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap();
        }
    });
    let n = |i: usize| sums[i].load(Relaxed);
    println!(
        "{} programs ({} not translated; the validator refuses {} first forms): {} have another second form of {asked} (loops {}, zeros {}, roots {}, fast {}, short {}); {} bind {} root constant \
         buffers for constants of tables, {} of them read at computed places, {} past 64 KiB, and {} for tables' lists; {} still read a word \
         or a shift from memory; {} -> {} bytes",
        n(1), n(0), n(12), n(2), n(3), n(4), n(5), n(15), n(16), n(6), n(7), n(10), n(11), n(13), n(14), n(8), n(9)
    );
    for (what, n) in meshes.into_inner().unwrap() {
        println!("mesh programs {n:6}  {what}");
    }
    let faults = faults.into_inner().unwrap();
    assert!(faults.is_empty(), "{} faults: {:#?}", faults.len(), &faults[..faults.len().min(20)]);
    assert!([3, 4, 5, 15, 16].into_iter().all(|k| n(k) > 0) && n(11) == 0 && n(12) * 10 < n(1));
    assert_eq!((n(6) > 0, n(13) > 0), (asked.contains("all") || asked.contains("roots"), asked.contains("all") || asked.contains("lists")));
}
