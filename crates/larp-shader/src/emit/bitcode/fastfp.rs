// C4SECOND. SPDX-License-Identifier: GPL-3.0-or-later
//! Which 32-bit float operations a module is written with LLVM's `fast` for (`opt::FAST`; docs/topics/core3-card.md "A second form
//! of the programs"): the driver's compiler may reorder and fuse those.
//!
//! All sums, differences and products, but for: what the position, depth, render target and viewport index, clip and cull outputs
//! are computed from (passes that draw a thing twice need the same bits both times); what a test for an infinity or for no number
//! reads; quotients; sums and products of what may be an infinity (`log2(0) * 0.25` into `exp2` is 0 by design); negations. The
//! title's own tests of a float's class are compares of its bits: what they read is not among the exceptions.
//!
//! After Darner's 4de3c62e (trustno1-coder), a hand port of Vodka 0.6.1's by skuza with its rule for the water's foam, by way of
//! DropItLikeItsHot. GPL-3.0-or-later.

use super::{Bin, Cast, Const, Module, Op, TypeDef, V, for_each_operand, pred};

/// The kinds of outputs whose bits stay as they are: position (3), render target and viewport index (4, 5), clip and cull distance
/// (6, 7), depth and its two bounds (17 to 19).
pub(crate) fn strict_kind(kind: u8) -> bool {
    matches!(kind, 3..=7 | 17..=19)
}

/// Puts the instruction that makes `v` in `strict` and in `work`, once.
fn mark(v: V, strict: &mut [bool], work: &mut Vec<u32>) {
    if let V::Inst(i) = v
        && !std::mem::replace(&mut strict[i as usize], true)
    {
        work.push(i);
    }
}

impl Module {
    /// Has the module written with `fast` where [`Self::fast_bin`] says, the outputs of the signature's ids `strict` as they are.
    pub fn set_fast(&mut self, strict: Vec<u32>) {
        self.fast = Some(strict);
    }

    pub(crate) fn float_of(&self, v: V) -> Option<f32> {
        let V::Const(c) = v else { return None };
        match self.consts[c as usize] {
            (ty, Const::Float(bits)) if matches!(self.types[ty.0 as usize], TypeDef::Float) => Some(f32::from_bits(bits)),
            _ => None,
        }
    }

    fn is_float(&self, i: u32) -> bool {
        matches!(self.types[self.insts[i as usize].ty.0 as usize], TypeDef::Float)
    }

    /// Whether `v` may be an infinity or no number by what makes it: a quotient, `exp2`, `log2`, `rsqrt`, a constant that is none;
    /// through `fabs`, negations, choices and casts, `deep` steps back.
    fn may_be_endless(&self, v: V, deep: u32) -> bool {
        let V::Inst(i) = v else { return self.float_of(v).is_some_and(|x| !x.is_finite()) };
        match &self.insts[i as usize].op {
            Op::Bin(Bin::SDiv, _, _) => self.is_float(i),
            Op::Call(f, args) if self.funcs[*f as usize].name == "dx.op.unary.f32" => {
                match args.first().and_then(|&op| self.int_value(op)) {
                    Some(21 | 23 | 25) => true,
                    Some(6) if deep > 0 => args.get(1).is_some_and(|&a| self.may_be_endless(a, deep - 1)),
                    _ => false,
                }
            }
            Op::Bin(Bin::Sub, a, b) if deep > 0 && self.is_float(i) && self.float_of(*a) == Some(0.0) => self.may_be_endless(*b, deep - 1),
            Op::Select(_, a, b) if deep > 0 => self.may_be_endless(*a, deep - 1) || self.may_be_endless(*b, deep - 1),
            Op::Phi(arms) if deep > 0 => arms.iter().any(|&(a, _)| self.may_be_endless(a, deep - 1)),
            Op::Cast(Cast::Bitcast, a) if deep > 0 => self.may_be_endless(*a, deep - 1),
            _ => false,
        }
    }

    /// By instruction: whether its bits stay as they are, with the outputs `ids` as they are.
    pub(super) fn strict_floats(&self, ids: &[u32]) -> Vec<bool> {
        let mut strict = vec![false; self.insts.len()];
        let mut work: Vec<u32> = Vec::new();
        // Strict themselves, what they are computed from not: put in last, for the way back from an output to go on through them.
        let mut own: Vec<u32> = Vec::new();
        let body = || self.blocks.iter().flat_map(|b| b.body.iter().copied());
        for i in body() {
            match &self.insts[i as usize].op {
                Op::Bin(Bin::SDiv, _, _) if self.is_float(i) => own.push(i),
                Op::Bin(Bin::Add | Bin::Sub | Bin::Mul, a, b)
                    if self.is_float(i) && (self.may_be_endless(*a, 2) || self.may_be_endless(*b, 2)) =>
                {
                    own.push(i);
                }
                Op::Cmp(pred::ORD | pred::UNO, a, b) => {
                    mark(*a, &mut strict, &mut work);
                    mark(*b, &mut strict, &mut work);
                }
                Op::Call(f, args) => {
                    let name = self.funcs[*f as usize].name.as_str();
                    let stored = (name.starts_with("dx.op.storeOutput.") || name.starts_with("dx.op.storeVertexOutput."))
                        && args.get(1).and_then(|&id| self.int_value(id)).is_some_and(|id| ids.iter().any(|&s| i64::from(s) == id));
                    let read = if stored {
                        args.get(4)
                    } else if name.starts_with("dx.op.isSpecialFloat.") {
                        args.get(1)
                    } else {
                        None
                    };
                    if let Some(&v) = read {
                        mark(v, &mut strict, &mut work);
                    }
                }
                _ => {}
            }
        }
        // (What a thread's memory shared with its group gives may be any value stored there.)
        let mut stored = false;
        while let Some(i) = work.pop() {
            if matches!(self.insts[i as usize].op, Op::Load(..)) && !std::mem::replace(&mut stored, true) {
                for s in body() {
                    if let Op::Store(_, v) = self.insts[s as usize].op {
                        mark(v, &mut strict, &mut work);
                    }
                }
            }
            for_each_operand(&self.insts[i as usize].op, |v| mark(v, &mut strict, &mut work));
        }
        for i in own {
            strict[i as usize] = true;
        }
        strict
    }

    /// Whether operation `i` is written with `fast`.
    pub(super) fn fast_bin(&self, i: u32, strict: &[bool]) -> bool {
        let Op::Bin(op, a, _) = self.insts[i as usize].op else { return false };
        matches!(op, Bin::Add | Bin::Sub | Bin::Mul)
            && self.is_float(i)
            && !strict[i as usize]
            && !(op == Bin::Sub && self.float_of(a) == Some(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Attr, Bin, Module, V, pred};

    /// A module with a float `x` read from the group's memory.
    fn module() -> (Module, usize, V) {
        let mut m = Module::default();
        let b = m.new_block();
        let f = m.float();
        let g = m.global("x", f, 3);
        let x = m.load(b, g);
        (m, b, x)
    }

    fn fast(m: &Module, ids: &[u32], of: &[V]) -> Vec<bool> {
        let strict = m.strict_floats(ids);
        of.iter().map(|&v| matches!(v, V::Inst(i) if m.fast_bin(i, &strict))).collect()
    }

    #[test]
    fn c4second_sums_and_products_are_fast_and_negations_are_not() {
        let (mut m, b, x) = module();
        let (two, zero) = (m.f32(2f32.to_bits()), m.f32(0));
        let product = m.bin(b, Bin::Mul, x, two);
        let sum = m.bin(b, Bin::Add, product, x);
        let negation = m.bin(b, Bin::Sub, zero, sum);
        assert_eq!(fast(&m, &[], &[product, sum, negation]), [true, true, false]);
    }

    #[test]
    fn c4second_what_may_be_endless_or_is_tested_for_it_is_not_fast() {
        let (mut m, b, x) = module();
        let (one, two) = (m.f32(1f32.to_bits()), m.f32(2f32.to_bits()));
        let quotient = m.bin(b, Bin::SDiv, one, x);
        let after = m.bin(b, Bin::Mul, quotient, two);
        let before = m.bin(b, Bin::Mul, x, two);
        let read = m.bin(b, Bin::Add, before, two);
        m.cmp(b, pred::UNO, read, read);
        let other = m.bin(b, Bin::Add, x, two);
        assert_eq!(fast(&m, &[], &[quotient, after, before, read, other]), [false, false, false, false, true]);
    }

    #[test]
    fn c4second_what_a_position_is_made_of_keeps_its_bits_also_behind_a_quotient() {
        let (mut m, b, x) = module();
        let (one, two) = (m.f32(1f32.to_bits()), m.f32(2f32.to_bits()));
        let below = m.bin(b, Bin::Mul, x, two);
        let position = m.bin(b, Bin::SDiv, one, below);
        let colour = m.bin(b, Bin::Add, x, two);
        let (void, i32t, i8t, f32t) = (m.void(), m.int(32), m.int(8), m.float());
        let ty = m.func_ty(void, vec![i32t, i32t, i32t, i8t, f32t]);
        let store = m.function("dx.op.storeOutput.f32", ty, Some(Attr::NoUnwind), false);
        let (op, row, col) = (m.i32(5), m.i32(0), m.i8(0));
        for (id, v) in [(0, position), (1, colour)] {
            let id = m.i32(id);
            m.call(b, store, vec![op, id, row, col, v]);
        }
        assert_eq!(fast(&m, &[0], &[below, colour]), [false, true]);
        assert_eq!(fast(&m, &[], &[below, colour]), [true, true]);
        assert_eq!((0..32).filter(|&k| super::strict_kind(k)).collect::<Vec<_>>(), [3, 4, 5, 6, 7, 17, 18, 19]);
    }
}
