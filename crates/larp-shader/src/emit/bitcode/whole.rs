// C4WHOLE. SPDX-License-Identifier: GPL-3.0-or-later
//! Halves that stay whole floats between two operations (`opt::WHOLE`; docs/topics/core3-card.md "A second form of the
//! programs"): a float rounded to a half by the card's conversion (`opt::SHORT`, `lower.rs` `f16_bits`) and widened again is that
//! float. A sum of products of halves is then rounded once, where the program keeps it, and not behind every step.
//!
//! The numbers are not the console's to the last bit of a half: nearer to the sum without any rounding, and one past the largest
//! half stays a number between two operations where the console has an infinity. What the title rounds toward zero stays rounded.

use super::{Bin, Const, Module, Op, V};

/// What `f16_bits` adds of a float to itself before the card cuts it to a half.
pub(crate) const HALF_BIT: f32 = std::f32::consts::LN_2 / 2048.0;

impl Module {
    fn made_by(&self, v: V) -> Option<&Op> {
        let V::Inst(i) = v else { return None };
        Some(&self.insts[i as usize].op)
    }

    /// The operands of the call that makes `v`, if it is one of `name`, behind the operation's number.
    fn call_of(&self, v: V, name: &str) -> Option<&[V]> {
        let (made, args) = self.called(v)?;
        (made == name).then(|| args.get(1..)).flatten()
    }

    fn dword(&self, v: V) -> Option<u32> {
        self.whole(v)?.try_into().ok()
    }

    /// The bits `v` can have set, by the instruction that makes it alone.
    fn may_have(&self, v: V) -> u32 {
        if let Some(k) = self.dword(v) {
            return k;
        }
        match self.made_by(v) {
            Some(&Op::Bin(Bin::And, a, b)) => self.dword(a).unwrap_or(!0) & self.dword(b).unwrap_or(!0),
            Some(&Op::Bin(Bin::Shl, _, k)) => self.dword(k).filter(|&k| k < 32).map_or(!0, |k| !0 << k),
            Some(&Op::Bin(Bin::LShr, _, k)) => self.dword(k).filter(|&k| k < 32).map_or(!0, |k| !0 >> k),
            Some(Op::Call(..)) if self.call_of(v, "legacyF32ToF16").is_some() => 0xFFFF,
            _ => !0,
        }
    }

    /// The conversion to a half whose result lies in the low 16 bits of `v`, or in the high ones: what it converts.
    fn half_in(&self, v: V, high: bool, deep: u32) -> Option<V> {
        let bits = if high { 0xFFFF_0000 } else { 0xFFFF };
        let deep = deep.checked_sub(1)?;
        match self.made_by(v)? {
            Op::Call(..) if !high => self.call_of(v, "legacyF32ToF16")?.first().copied(),
            &Op::Bin(Bin::And, a, b) => match (self.dword(a), self.dword(b)) {
                (_, Some(k)) if k & bits == bits => self.half_in(a, high, deep),
                (Some(k), _) if k & bits == bits => self.half_in(b, high, deep),
                _ => None,
            },
            &Op::Bin(Bin::Or, a, b) => match (self.may_have(a) & bits, self.may_have(b) & bits) {
                (_, 0) => self.half_in(a, high, deep),
                (0, _) => self.half_in(b, high, deep),
                _ => None,
            },
            &Op::Bin(Bin::LShr, a, k) if !high && self.dword(k) == Some(16) => self.half_in(a, true, deep),
            &Op::Bin(Bin::Shl, a, k) if high && self.dword(k) == Some(16) => self.half_in(a, false, deep),
            _ => None,
        }
    }

    /// The float instruction `i` widens from the half it was rounded to.
    pub(super) fn never_a_half(&self, i: u32) -> Option<V> {
        let &[half] = self.call_of(V::Inst(i), "legacyF16ToF32")? else { return None };
        let cut = self.half_in(half, false, 12)?;
        // (To nearest: `f + f * HALF_BIT`.)
        let &[f, by, plus] = self.call_of(cut, "tertiary.f32")? else { return None };
        let V::Const(k) = by else { return None };
        (f == plus && matches!(self.consts[k as usize].1, Const::Float(k) if k == HALF_BIT.to_bits())).then_some(f)
    }
}
