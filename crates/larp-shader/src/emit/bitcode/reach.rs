//! What the integers of a module can be, and the buffer reads that become one
//! (`opt::RANGES`, `opt::WIDE`; docs/topics/shader-size.md "Fewer instructions for the driver").
//!
//! The lowering bounds every buffer offset and guards every sum with a view's start, whatever
//! the offset is, and writes a console read of several dwords as one read a dword. Most
//! offsets are constants or small indices: their bounds and guards can never act, and reads
//! of dwords side by side are one read.

use std::collections::{HashMap, HashSet};

use super::opt::Effect;
use super::{Bin, Cast, Const, Inst, Module, Op, TypeDef, V, for_each_operand, pred};
use crate::emit::shader::{OFFSET_LIMIT, ROOT_CBV_SPACE, SLOT_SHIFTS};

/// Up to here a byte offset needs no clamp ([`OFFSET_LIMIT`]): it is past every host buffer
/// from the clamp's limit on, and 1 GiB short of the wrap the clamp is there for.
const UNCLAMPED: u64 = 0xBFFF_FFFF;
/// How many instructions deep a value is followed.
const DEEP: u32 = 8;

/// What is known of an integer: it is at most `most`, and only bits of `may` can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reach {
    most: u64,
    may: u64,
}

/// Every bit up to `x`'s highest.
fn fill(x: u64) -> u64 {
    if x == 0 { 0 } else { u64::MAX >> x.leading_zeros() }
}

fn all_of(bits: u32) -> u64 {
    if bits >= 64 { !0 } else { (1 << bits) - 1 }
}

impl Reach {
    fn new(most: u64, may: u64) -> Self {
        let may = may & fill(most);
        Reach { most: most.min(may), may }
    }
    fn either(self, o: Self) -> Self {
        Reach { most: self.most.max(o.most), may: self.may | o.may }
    }
}

/// The parts of an offset: what it adds up besides constants (a clamp on the way as its
/// constant), in order, and the constants' sum.
type Sum = (Vec<V>, u32);

/// One read of a block that can join others.
struct Read {
    /// Its place in the block.
    at: usize,
    inst: u32,
    offset: V,
    /// The constant part of its offset.
    from: i32,
    dwords: i32,
}

impl Module {
    fn width(&self, v: V) -> Option<u32> {
        match self.types[self.type_of(v).0 as usize] {
            TypeDef::Int(bits) => Some(bits),
            _ => None,
        }
    }

    /// An integer constant's bits.
    pub(super) fn whole(&self, v: V) -> Option<u64> {
        let bits = self.width(v)?;
        self.int_value(v).map(|x| x as u64 & all_of(bits))
    }

    /// The function and arguments of `v`, a call.
    pub(super) fn called(&self, v: V) -> Option<(&str, &[V])> {
        let V::Inst(i) = v else { return None };
        let Op::Call(f, args) = &self.insts[i as usize].op else { return None };
        let name = self.funcs[*f as usize].name.as_str();
        Some((name.strip_prefix("dx.op.").unwrap_or(name), args))
    }

    /// The opcode and the two sources of `v`, a `dx.op.binary.i32`.
    fn binary(&self, v: V) -> Option<(i64, V, V)> {
        match self.called(v)? {
            ("binary.i32", &[op, a, b]) => Some((self.int_value(op)?, a, b)),
            _ => None,
        }
    }

    /// C4SECOND: whether the float `v` is a number and finite whatever runs, from the instructions up to
    /// `deep` above it.
    pub(crate) fn finite(&self, v: V, deep: u32) -> bool {
        let bits_are = |bits: u32| bits & 0x7f80_0000 != 0x7f80_0000;
        match v {
            V::Const(c) => matches!(self.consts[c as usize].1, Const::Float(bits) if bits_are(bits)),
            V::Inst(_) if deep == 0 => false,
            V::Inst(i) => match &self.insts[i as usize].op {
                // (The greatest 32-bit integer is a float of 2^32.)
                Op::Cast(Cast::UiToFp | Cast::SiToFp, _) => true,
                &Op::Cast(Cast::Bitcast, x) => self.whole(x).is_some_and(|k| bits_are(k as u32)),
                &Op::Select(_, a, b) => self.finite(a, deep - 1) && self.finite(b, deep - 1),
                Op::Call(..) => match self.called(v) {
                    // Saturate, which makes no number a zero; FAbs.
                    Some(("unary.f32", &[op, x])) => match self.int_value(op) {
                        Some(7) => true,
                        Some(6) => self.finite(x, deep - 1),
                        _ => false,
                    },
                    // FMax, FMin.
                    Some(("binary.f32", &[op, a, b])) => {
                        matches!(self.int_value(op), Some(35 | 36)) && self.finite(a, deep - 1) && self.finite(b, deep - 1)
                    }
                    _ => false,
                },
                _ => false,
            },
            V::Global(_) | V::Func(_) => false,
        }
    }

    /// C4SECOND: whether `v` is a float constant, finite and not zero.
    pub(crate) fn a_number(&self, v: V) -> bool {
        let V::Const(c) = v else { return false };
        matches!(self.consts[c as usize].1, Const::Float(bits) if bits & 0x7f80_0000 != 0x7f80_0000 && bits << 1 != 0)
    }

    /// The binding of handle `v`: its first register, space and class (0 a shader view).
    pub(super) fn binding(&self, v: V) -> Option<(u64, u64, u64)> {
        let ("annotateHandle", annotated) = self.called(v)? else { return None };
        let ("createHandleFromBinding", made) = self.called(*annotated.get(1)?)? else { return None };
        let V::Const(bind) = *made.get(1)? else { return None };
        let Const::Aggregate(fields) = &self.consts[bind as usize].1 else { return None };
        let field = |n: usize| match self.consts[*fields.get(n)? as usize].1 {
            Const::Int(x) => Some(x as u64 & 0xffff_ffff),
            _ => None,
        };
        Some((field(0)?, field(2)?, field(3)?))
    }

    /// Whether `v` is a dword read from the host's table of view shifts, which holds 0, 4, 8
    /// and 12 (`shader::SLOT_SHIFTS`).
    fn is_shift(&self, v: V) -> bool {
        let V::Inst(i) = v else { return false };
        let Op::Extract(read, _) = self.insts[i as usize].op else { return false };
        let Some((name, args)) = self.called(read) else { return false };
        name.starts_with("rawBufferLoad")
            && args.get(1).is_some_and(|&h| self.binding(h) == Some((u64::from(SLOT_SHIFTS), u64::from(ROOT_CBV_SPACE), 0)))
    }

    /// What is known of the integer `v`, from the instructions up to `deep` above it.
    fn reach(&self, v: V, deep: u32) -> Reach {
        let Some(bits) = self.width(v) else { return Reach::new(!0, !0) };
        let all = all_of(bits);
        let any = Reach::new(all, all);
        if let Some(k) = self.whole(v) {
            return Reach::new(k, k);
        }
        let V::Inst(i) = v else { return any };
        if deep == 0 {
            return any;
        }
        let of = |v: V| self.reach(v, deep - 1);
        match &self.insts[i as usize].op {
            &Op::Bin(op, a, b) => {
                let kb = self.whole(b);
                // The bits below which a sum or product of the two has none.
                let low = |a: Reach, b: Reach| a.may.trailing_zeros().min(b.may.trailing_zeros()).min(bits - 1);
                match (op, kb) {
                    (Bin::And, _) => {
                        let (a, b) = (of(a), of(b));
                        Reach::new(a.most.min(b.most), a.may & b.may)
                    }
                    (Bin::Or | Bin::Xor, _) => {
                        let (a, b) = (of(a), of(b));
                        Reach::new(a.most.saturating_add(b.most).min(all), a.may | b.may)
                    }
                    (Bin::Add, _) => {
                        let (a, b) = (of(a), of(b));
                        let most = a.most.checked_add(b.most).filter(|&m| m <= all).unwrap_or(all);
                        Reach::new(most, all & !all_of(low(a, b)))
                    }
                    (Bin::Sub, _) => {
                        let (a, b) = (of(a), of(b));
                        Reach::new(all, all & !all_of(low(a, b)))
                    }
                    (Bin::Mul, _) => {
                        let (a, b) = (of(a), of(b));
                        let most = a.most.checked_mul(b.most).filter(|&m| m <= all).unwrap_or(all);
                        let zeros = (a.may.trailing_zeros().min(63) + b.may.trailing_zeros().min(63)).min(bits - 1);
                        Reach::new(most, all & !all_of(zeros))
                    }
                    (Bin::Shl, Some(n)) if n < u64::from(bits) => {
                        let a = of(a);
                        let may = (a.may << n) & all;
                        Reach::new(if a.most <= all >> n { a.most << n } else { all }, may)
                    }
                    (Bin::LShr, Some(n)) if n < u64::from(bits) => {
                        let a = of(a);
                        Reach::new(a.most >> n, a.may >> n)
                    }
                    (Bin::LShr, _) => {
                        let a = of(a);
                        Reach::new(a.most, fill(a.most))
                    }
                    (Bin::AShr, Some(n)) if n < u64::from(bits) => {
                        let a = of(a);
                        if a.most <= all >> 1 { Reach::new(a.most >> n, a.may >> n) } else { any }
                    }
                    (Bin::UDiv, Some(n)) if n != 0 => {
                        let most = of(a).most / n;
                        Reach::new(most, fill(most))
                    }
                    (Bin::URem, Some(n)) if n != 0 => {
                        let most = of(a).most.min(n - 1);
                        Reach::new(most, fill(most))
                    }
                    _ => any,
                }
            }
            &Op::Select(_, a, b) => of(a).either(of(b)),
            &Op::Cast(Cast::ZExt, a) => of(a),
            &Op::Cast(Cast::Bitcast, a) if self.is_shift(a) => Reach::new(12, 12),
            Op::Phi(incoming) if deep > 2 => incoming
                .iter()
                .map(|&(v, _)| self.reach(v, deep.min(4) - 1))
                .reduce(Reach::either)
                .unwrap_or(any),
            Op::Call(..) => match self.called(v) {
                Some(("binary.i32", &[op, a, b])) => match self.int_value(op) {
                    // UMax, UMin.
                    Some(39) => of(a).either(of(b)),
                    Some(40) => {
                        let (a, b) = (of(a), of(b));
                        Reach::new(a.most.min(b.most), a.may | b.may)
                    }
                    _ => any,
                },
                // Countbits.
                Some(("unaryBits.i32", args)) if self.int_value(args[0]) == Some(31) => Reach::new(32, 63),
                _ => any,
            },
            _ => any,
        }
    }

    /// The value instruction `i` has whatever runs, by what its operands can be: a constant or
    /// an earlier value.
    pub(super) fn bounded(&mut self, i: u32) -> Option<V> {
        let ty = self.insts[i as usize].ty;
        let int = |v: V| v;
        match self.insts[i as usize].op {
            Op::Bin(op @ (Bin::And | Bin::LShr | Bin::Add | Bin::Sub), a, b) => {
                let bits = self.width(a)?;
                match op {
                    Bin::And => {
                        let (a, b, m) = match (self.whole(a), self.whole(b)) {
                            (_, Some(m)) => (a, b, m),
                            (Some(m), _) => (b, a, m),
                            _ => return None,
                        };
                        let _ = b;
                        let may = self.reach(a, DEEP).may;
                        if may & !m == 0 {
                            Some(a)
                        } else if may & m == 0 {
                            Some(self.int_const(ty, 0))
                        } else {
                            None
                        }
                    }
                    Bin::LShr => {
                        let n = self.whole(b).filter(|&n| n < u64::from(bits))?;
                        (self.reach(a, DEEP).most >> n == 0).then(|| self.int_const(ty, 0))
                    }
                    // `(x - y) + y`, `(x + y) - y`.
                    Bin::Add => {
                        let less = |v: V, y: V| match v {
                            V::Inst(s) => match self.insts[s as usize].op {
                                Op::Bin(Bin::Sub, x, z) if z == y => Some(x),
                                _ => None,
                            },
                            _ => None,
                        };
                        less(a, b).or_else(|| less(b, a)).map(int)
                    }
                    _ => match a {
                        V::Inst(s) => match self.insts[s as usize].op {
                            Op::Bin(Bin::Add, x, y) if y == b => Some(x),
                            Op::Bin(Bin::Add, x, y) if x == b => Some(y),
                            _ => None,
                        },
                        _ => None,
                    },
                }
            }
            Op::Cmp(p, a, b) if (pred::EQ..=pred::SLE).contains(&p) => {
                let bits = self.width(a)?;
                let all = all_of(bits);
                // Whether a sum passed the type's end, asked by comparing it with a term.
                if p == pred::IULT
                    && let V::Inst(s) = a
                    && let Op::Bin(Bin::Add, x, y) = self.insts[s as usize].op
                    && (x == b || y == b)
                {
                    let (x, y) = (self.reach(x, DEEP).most, self.reach(y, DEEP).most);
                    if x.checked_add(y).is_some_and(|m| m <= all) {
                        return Some(self.bool(false));
                    }
                }
                let k = self.whole(b)?;
                let a = self.reach(a, DEEP);
                // A signed comparison of two numbers without a sign is the unsigned one.
                let plain = a.most <= all >> 1 && k <= all >> 1;
                let holds = match p {
                    pred::EQ | pred::NE if k & !a.may != 0 || k > a.most => p == pred::NE,
                    pred::IULT if a.most < k => true,
                    pred::IULT if k == 0 => false,
                    pred::IUGE if a.most < k => false,
                    pred::IUGE if k == 0 => true,
                    pred::IUGT if a.most <= k => false,
                    pred::IULE if a.most <= k => true,
                    pred::SLT if plain && a.most < k => true,
                    pred::SLT if plain && k == 0 => false,
                    pred::SGE if plain && a.most < k => false,
                    pred::SGE if plain && k == 0 => true,
                    pred::SGT if plain && a.most <= k => false,
                    pred::SLE if plain && a.most <= k => true,
                    _ => return None,
                };
                Some(self.bool(holds))
            }
            Op::Call(..) => {
                let (op, a, b) = self.binary(V::Inst(i))?;
                if !(37..=40).contains(&op) {
                    return None;
                }
                if let (Some(x), Some(y)) = (self.whole(a), self.whole(b)) {
                    let less = if op < 39 { (x as u32 as i32) < y as u32 as i32 } else { x < y };
                    // IMax 37, IMin 38, UMax 39, UMin 40.
                    return Some(if less == (op % 2 == 1) { b } else { a });
                }
                let (a, b, k) = match (self.whole(a), self.whole(b)) {
                    (_, Some(k)) => (a, b, k),
                    (Some(k), _) => (b, a, k),
                    _ => return None,
                };
                let most = self.reach(a, DEEP).most;
                match op {
                    39 if most <= k => Some(b),
                    40 if most <= k => Some(a),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The offset of the raw read, store or atomic `i` without its clamp, where it cannot come
    /// near the wrap the clamp is there for (`Shader::op`). Returns whether it had one.
    pub(super) fn unclamp(&mut self, i: u32) -> bool {
        let Some((name, args)) = self.called(V::Inst(i)) else { return false };
        // atomicBinOp takes its operation before the coordinate.
        let at = match name.split('.').next() {
            Some("rawBufferLoad" | "rawBufferStore" | "atomicCompareExchange") => 1,
            Some("atomicBinOp") => 2,
            _ => return false,
        } + 1;
        let Some(&offset) = args.get(at) else { return false };
        let Some((40, x, limit)) = self.binary(offset) else { return false };
        if self.whole(limit) != Some(u64::from(OFFSET_LIMIT)) || self.reach(x, DEEP).most > UNCLAMPED {
            return false;
        }
        let Op::Call(_, args) = &mut self.insts[i as usize].op else { return false };
        args[at] = x;
        true
    }

    /// Adds the terms of `v` to `into`; returns the sum of its constants.
    fn terms(&self, v: V, into: &mut Vec<V>, deep: u32) -> u32 {
        if let Some(k) = self.whole(v) {
            return k as u32;
        }
        if deep > 0
            && let V::Inst(i) = v
        {
            if let Op::Bin(Bin::Add, a, b) = self.insts[i as usize].op {
                return self.terms(a, into, deep - 1).wrapping_add(self.terms(b, into, deep - 1));
            }
            if let Some((40, x, limit)) = self.binary(v)
                && self.whole(limit) == Some(u64::from(OFFSET_LIMIT))
            {
                into.push(limit);
                return self.terms(x, into, deep - 1);
            }
        }
        into.push(v);
        0
    }

    fn sum(&self, v: V) -> Sum {
        let mut terms = Vec::new();
        let k = self.terms(v, &mut terms, DEEP);
        terms.sort_unstable();
        (terms, k)
    }

    /// `v` computed again from what [`Self::terms`] takes for its terms, into `body`.
    fn again(&mut self, v: V, deep: u32, body: &mut Vec<u32>) -> V {
        let V::Inst(i) = v else { return v };
        if deep == 0 {
            return v;
        }
        let op = match self.insts[i as usize].op.clone() {
            Op::Bin(Bin::Add, a, b) => {
                let (a, b) = (self.again(a, deep - 1, body), self.again(b, deep - 1, body));
                Op::Bin(Bin::Add, a, b)
            }
            Op::Call(f, args) => match self.binary(v) {
                Some((40, x, limit)) if self.whole(limit) == Some(u64::from(OFFSET_LIMIT)) => {
                    let x = self.again(x, deep - 1, body);
                    Op::Call(f, vec![args[0], x, limit])
                }
                _ => return v,
            },
            _ => return v,
        };
        let ty = self.insts[i as usize].ty;
        self.insts.push(Inst { ty, op });
        let new = self.insts.len() as u32 - 1;
        body.push(new);
        V::Inst(new)
    }

    /// The first dwords read by `i`, a raw read of 32-bit components aligned to a dword:
    /// function, handle, offset and how many.
    fn raw_read(&self, i: u32) -> Option<(u32, V, V, i32)> {
        let Op::Call(f, args) = &self.insts[i as usize].op else { return None };
        let name = self.funcs[*f as usize].name.as_str();
        if !matches!(name, "dx.op.rawBufferLoad.f32" | "dx.op.rawBufferLoad.i32") {
            return None;
        }
        let &[_, handle, offset, _, mask, align] = &args[..] else { return None };
        let n = match self.int_value(mask)? & 0xff {
            1 => 1,
            3 => 2,
            7 => 3,
            15 => 4,
            _ => return None,
        };
        (self.int_value(align)? == 4).then_some((*f, handle, offset, n))
    }

    /// `opt::WIDE`: the reads of a block whose offsets into one buffer differ by constants, with
    /// no store, barrier or other effect between them, become reads of up to four dwords.
    ///
    /// A raw read gives 0 for each dword past its buffer, however many it reads, so the dwords
    /// are the same. The one offset a wide read has is clamped as its lowest dword's was: reads
    /// join only on one side of a sum's sign (`x - 4` and `x` do not: the first may wrap). Only
    /// where the program itself puts a record's start less than 16 bytes before the buffer's do
    /// the record's dwords past the start read 0 as those before it do.
    /// Returns whether any joined.
    pub(super) fn widen(&mut self) -> bool {
        // Reads something else than a component is taken from.
        let mut odd: HashSet<u32> = HashSet::new();
        for blk in &self.blocks {
            for &i in blk.phis.iter().chain(&blk.body) {
                match self.insts[i as usize].op {
                    Op::Extract(V::Inst(of), n) if n < 4 => {
                        let _ = of;
                    }
                    ref op => for_each_operand(op, |v| {
                        if let V::Inst(of) = v {
                            odd.insert(of);
                        }
                    }),
                }
            }
        }
        let effects = self.effects();
        // Per joined read: the wide one, and which of its dwords the read's first is.
        let mut joined: HashMap<u32, (V, u32)> = HashMap::new();
        for b in 0..self.blocks.len() {
            let mut epoch = 0u32;
            let mut found: HashMap<(u32, V, u32, Vec<V>, u32), usize> = HashMap::new();
            let mut groups: Vec<Vec<Read>> = Vec::new();
            for (at, &i) in self.blocks[b].body.iter().enumerate() {
                if self.class(&effects, i) == Effect::Writes {
                    epoch += 1;
                    continue;
                }
                let Some((f, handle, offset, dwords)) = self.raw_read(i) else { continue };
                if odd.contains(&i) {
                    continue;
                }
                let (terms, k) = self.sum(offset);
                let from = k as i32;
                let read = Read { at, inst: i, offset, from, dwords };
                let group = *found.entry((f, handle, epoch, terms, k % 4)).or_insert_with(|| {
                    groups.push(Vec::new());
                    groups.len() - 1
                });
                groups[group].push(read);
            }
            // Per place in the block: the wide reads to put before it.
            let mut put: HashMap<usize, Vec<(u32, V, i32, Vec<(u32, u32)>)>> = HashMap::new();
            for mut reads in groups.into_iter().filter(|g| g.len() > 1) {
                reads.sort_by_key(|r| (r.from, r.at));
                let mut rest = &reads[..];
                while let Some(low) = rest.first() {
                    let end = low.from.saturating_add(16);
                    let n = rest
                        .iter()
                        .take_while(|r| r.from.saturating_add(4 * r.dwords) <= end && (r.from < 0) == (low.from < 0))
                        .count();
                    let (these, after) = rest.split_at(n.max(1));
                    rest = after;
                    if these.len() < 2 {
                        continue;
                    }
                    let first = these.iter().min_by_key(|r| r.at).expect("two");
                    let last = these.iter().map(|r| r.from + 4 * r.dwords).max().expect("two");
                    let parts = these.iter().map(|r| (r.inst, (r.from - low.from) as u32 / 4)).collect();
                    put.entry(first.at).or_default().push((low.inst, low.offset, (last - low.from) / 4, parts));
                }
            }
            if put.is_empty() {
                continue;
            }
            let body = std::mem::take(&mut self.blocks[b].body);
            let mut new = Vec::with_capacity(body.len());
            for (at, i) in body.into_iter().enumerate() {
                for (like, offset, dwords, parts) in put.remove(&at).into_iter().flatten() {
                    let offset = self.again(offset, DEEP, &mut new);
                    let Inst { ty, mut op } = self.insts[like as usize].clone();
                    let mask = self.i8((1u8 << dwords) - 1);
                    if let Op::Call(_, args) = &mut op {
                        // (The handle is the group's: made before its first read.)
                        args[2] = offset;
                        args[4] = mask;
                    }
                    self.insts.push(Inst { ty, op });
                    let wide = self.insts.len() as u32 - 1;
                    new.push(wide);
                    joined.extend(parts.into_iter().map(|(i, first)| (i, (V::Inst(wide), first))));
                }
                new.push(i);
            }
            self.blocks[b].body = new;
        }
        if joined.is_empty() {
            return false;
        }
        for blk in &self.blocks {
            for &i in &blk.body {
                if let Op::Extract(V::Inst(of), n) = self.insts[i as usize].op
                    && let Some(&(wide, first)) = joined.get(&of)
                {
                    self.insts[i as usize].op = Op::Extract(wide, first + n);
                }
            }
        }
        // (The reads that joined have no readers left.)
        for blk in &mut self.blocks {
            blk.body.retain(|i| !joined.contains_key(i));
        }
        true
    }
}
