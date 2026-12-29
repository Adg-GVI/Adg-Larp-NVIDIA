//! C4SECOND: what is the same each time round a loop is made once before it (`opt::LOOPS`;
//! docs/topics/shader-size.md "Fewer instructions for the driver").
//!
//! After Darner's pass (Jesper-Andersson's port ce6bd9ca of cafe's, GPL-3.0-or-later), with three
//! rules of ours: a derivative never moves out of a block that may not run; a buffer read moves
//! only where the program cannot change the buffer and only from code that surely runs (from
//! elsewhere just the reads of our own lists at fixed places: a place the title computed behind a
//! branch may be no place at all before it); and only so many reads leave one loop, each being a
//! register held all the way through it.
//!
//! `opt::STEPS` (C4STEPS; docs/topics/core3-card.md "A march's unchanging reads") takes more out, for programs whose loop's
//! header ends in a branch, behind which nothing surely runs:
//! - a read of our lists at a place made of literals and the stage's user data, from anywhere: a bind makes that place, and the
//!   lists are read through a view, past which there are zeros;
//! - from a block that every step which goes back runs: a view picked by such a dword, and what is read through a view of the
//!   heap, which has an end too. Where the loop is left in its first step this runs once for nothing.

use std::collections::BTreeMap;

use super::opt::{Effect, Tree};
use super::{Bin, Module, Op, Term, V, for_each_operand, successors};
use crate::emit::shader::{ROOT_CBV_SPACE, SLOT_SHIFTS, SLOT_TABLES, USER_DATA_SPACE};

/// At most so many buffer reads leave one loop.
const READS_OUT: u32 = 16;

/// `opt::STEPS`: at most so many dwords of them instead, those of every step first.
const DWORDS_OUT: u32 = 64;

/// How many instructions deep a place is followed ([`Module::made_of`]).
const DEEP: u32 = 10;

/// A loop: the blocks from which its header is reached again, with the header.
struct Loop {
    header: usize,
    /// The blocks that go back to it.
    back: Vec<usize>,
    inside: Vec<bool>,
    size: usize,
}

/// Where an instruction of a loop stands.
#[derive(Clone, Copy)]
struct Stands {
    /// It runs whenever the loop is entered, in the lanes that enter it.
    sure: bool,
    /// Whether every step that goes back runs it; none without `opt::STEPS`.
    each: Option<bool>,
}

/// Whether every path to block `b` runs block `a` (`above`: [`Tree::above`]).
fn rules(above: &[usize], a: usize, b: usize) -> bool {
    if above[a] == usize::MAX || above[b] == usize::MAX {
        return false;
    }
    let mut at = b;
    while at != a {
        if at == 0 {
            return false;
        }
        at = above[at];
    }
    true
}

/// What leaving a loop takes of an instruction.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaves {
    No,
    Yes,
    /// It counts against [`READS_OUT`] or [`DWORDS_OUT`].
    Read,
}

impl Module {
    /// A `dx.op` call's name without the prefix.
    fn op_name(&self, f: u32) -> &str {
        let name = self.funcs[f as usize].name.as_str();
        name.strip_prefix("dx.op.").unwrap_or(name)
    }

    /// Whether behind call `f` the lanes may be fewer, or anything else may have happened: a
    /// call with an effect that is not a store, an output or a barrier.
    fn ends_sure(&self, effects: &[Effect], f: u32) -> bool {
        const KEEPS: [&str; 11] = [
            "barrier",
            "storeOutput",
            "storeVertexOutput",
            "storePrimitiveOutput",
            "emitIndices",
            "setMeshOutputCounts",
            "bufferStore",
            "rawBufferStore",
            "textureStore",
            "atomicBinOp",
            "atomicCompareExchange",
        ];
        effects[f as usize] == Effect::Writes && !KEEPS.iter().any(|k| self.op_name(f).starts_with(k))
    }

    /// Whether `v` is made of literals and the stage's user data alone; `lists`: and of what our lists have at such places.
    fn made_of(&self, v: V, lists: bool, deep: u32) -> bool {
        let V::Inst(i) = v else { return matches!(v, V::Const(_)) };
        if deep == 0 {
            return false;
        }
        let of = |v: V| self.made_of(v, lists, deep - 1);
        match &self.insts[i as usize].op {
            &Op::Bin(_, a, b) | &Op::Cmp(_, a, b) => of(a) && of(b),
            &Op::Cast(_, x) => of(x),
            &Op::Select(c, a, b) => of(c) && of(a) && of(b),
            &Op::Extract(from, _) => {
                let Some((name, &[_, view, at, ..])) = self.called(from) else { return false };
                match self.binding(view) {
                    Some((_, space, 2)) => {
                        space == u64::from(USER_DATA_SPACE) && name.starts_with("cbufferLoadLegacy") && self.int_value(at).is_some()
                    }
                    Some((slot, space, 0)) => {
                        lists
                            && (slot, space) == (u64::from(SLOT_TABLES), u64::from(ROOT_CBV_SPACE))
                            && name.starts_with("rawBufferLoad")
                            && self.made_of(at, false, deep - 1)
                    }
                    _ => false,
                }
            }
            Op::Call(..) => matches!(self.called(v), Some(("binary.i32", &[_, a, b])) if of(a) && of(b)),
            _ => false,
        }
    }

    /// Whether `v` is the handle of a view of the heap.
    fn of_heap(&self, v: V) -> bool {
        let of = |v: V, what: &str| self.called(v).filter(|c| c.0 == what).and_then(|c| c.1.get(1).copied());
        of(v, "annotateHandle").and_then(|h| of(h, "createHandleFromHeap")).is_some()
    }

    /// `opt::STEPS`: whether call `name`, which runs in every step that goes back, picks one of the tables' views.
    fn picks(&self, name: &str, args: &[V]) -> bool {
        match (name, args) {
            ("annotateHandle", _) => true,
            ("createHandleFromHeap", &[_, index, sampler, _]) => {
                self.int_value(sampler) == Some(0) && self.made_of(index, true, DEEP)
            }
            _ => false,
        }
    }

    /// Whether instruction `i` of a loop, which stands so, may run before it instead. `every`: the program stores to no
    /// buffer.
    fn leaves(&self, effects: &[Effect], i: u32, Stands { sure, each }: Stands, every: bool) -> Leaves {
        let when = |yes: bool| if yes { Leaves::Yes } else { Leaves::No };
        match &self.insts[i as usize].op {
            Op::Bin(Bin::UDiv | Bin::URem, _, by) => when(self.int_value(*by).is_some_and(|k| k != 0)),
            Op::Bin(Bin::SDiv, _, by) => when(self.int_value(*by).is_some_and(|k| k != 0 && k != -1)),
            Op::Bin(..) | Op::Cast(..) | Op::Cmp(..) | Op::Select(..) | Op::Extract(..) | Op::Gep(..) => Leaves::Yes,
            Op::Load(_) => when(sure && self.class(effects, i) == Effect::Pure),
            Op::Call(f, args) => {
                let name = self.op_name(*f);
                match effects[*f as usize] {
                    Effect::Pure if sure || each == Some(true) && self.picks(name, args) => Leaves::Yes,
                    Effect::Pure => {
                        let base = name.split('.').next().unwrap_or(name);
                        match base {
                            // (83 to 86: the derivatives, which take the neighbours' values.)
                            "unary" => when(args.first().and_then(|&code| self.int_value(code)).is_some_and(|c| !(83..=86).contains(&c))),
                            "unaryBits" | "binary" | "tertiary" | "quaternary" | "isSpecialFloat" | "legacyF16ToF32"
                            | "legacyF32ToF16" | "makeDouble" | "splitDouble" | "dot2" | "dot3" | "dot4" => Leaves::Yes,
                            // A row of a constant buffer at a constant place: the same in every
                            // lane, and it lies in the buffer.
                            "cbufferLoadLegacy" => when(args.get(2).is_some_and(|&row| self.int_value(row).is_some())),
                            _ => Leaves::No,
                        }
                    }
                    Effect::Reads if self.fixed_read(i, every) => {
                        let &[_, view, at, ..] = &args[..] else { return Leaves::No };
                        let ours = |slot: u8| self.binding(view) == Some((u64::from(slot), u64::from(ROOT_CBV_SPACE), 0));
                        let listed = || {
                            ours(SLOT_TABLES)
                                && (self.int_value(at).is_some() || each.is_some() && self.made_of(at, false, DEEP))
                        };
                        // (The shifts have a place for every slot, which is what the lists hold.)
                        let seen = || self.of_heap(view) || ours(SLOT_SHIFTS) && self.made_of(at, true, DEEP);
                        if sure || listed() || each == Some(true) && seen() { Leaves::Read } else { Leaves::No }
                    }
                    _ => Leaves::No,
                }
            }
            Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) | Op::Phi(_) => Leaves::No,
        }
    }

    /// A block between `from`, which ends with a branch, and `header`, for what leaves the loop.
    fn block_before(&mut self, from: usize, header: usize, tree: &mut Tree, loops: &mut [Loop], this: usize) -> usize {
        let new = self.new_block();
        self.blocks[new].term = Some(Term::Br(header));
        if let Some(Term::CondBr(c, t, f)) = self.blocks[from].term {
            let to = |b: usize| if b == header { new } else { b };
            self.blocks[from].term = Some(Term::CondBr(c, to(t), to(f)));
        }
        for n in 0..self.blocks[header].phis.len() {
            let p = self.blocks[header].phis[n];
            if let Op::Phi(incoming) = &mut self.insts[p as usize].op {
                incoming.iter_mut().filter(|x| x.1 == from).for_each(|x| x.1 = new);
            }
        }
        tree.above.push(from);
        tree.above[header] = new;
        tree.preds.push(vec![from]);
        tree.preds[header].iter_mut().filter(|p| **p == from).for_each(|p| *p = new);
        if let Some(at) = tree.order.iter().position(|&b| b == header) {
            tree.order.insert(at, new);
        }
        for (k, l) in loops.iter_mut().enumerate() {
            let around = k != this && l.inside[from] && l.inside[header];
            l.inside.push(around);
            l.size += usize::from(around);
        }
        new
    }

    /// The components taken of each instruction's result, a bit each.
    fn taken(&self) -> Vec<u32> {
        let mut taken = vec![0; self.insts.len()];
        for &i in self.blocks.iter().flat_map(|b| &b.body) {
            if let Op::Extract(V::Inst(from), n) = self.insts[i as usize].op {
                taken[from as usize] |= 1u32 << n.min(31);
            }
        }
        taken
    }

    /// `opt::LOOPS` (`steps`: `opt::STEPS`): moves what is the same each time round out of each loop, the innermost
    /// first. Whether anything moved.
    pub(super) fn hoist(&mut self, steps: bool) -> bool {
        if self.blocks.is_empty() {
            return false;
        }
        let effects = self.effects();
        let every = !self.stores_to_buffers();
        let (taken, most) = if steps { (self.taken(), DWORDS_OUT) } else { (Vec::new(), READS_OUT) };
        let mut tree = self.dominator_tree();
        // The blocks that go back, by the header they go back to.
        let mut back: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &b in &tree.order {
            for &s in successors(self.blocks[b].term).iter() {
                if s != 0 && rules(&tree.above, s, b) {
                    back.entry(s).or_default().push(b);
                }
            }
        }
        let mut loops: Vec<Loop> = Vec::with_capacity(back.len());
        for (header, from) in back {
            let mut inside = vec![false; self.blocks.len()];
            inside[header] = true;
            let mut todo = from.clone();
            while let Some(b) = todo.pop() {
                if !std::mem::replace(&mut inside[b], true) {
                    todo.extend(&tree.preds[b]);
                }
            }
            let size = inside.iter().filter(|&&x| x).count();
            loops.push(Loop { header, back: from, inside, size });
        }
        loops.sort_by_key(|l| (l.size, l.header));
        let mut made_in = vec![usize::MAX; self.insts.len()];
        for &b in &tree.order {
            for &i in self.blocks[b].phis.iter().chain(&self.blocks[b].body) {
                made_in[i as usize] = b;
            }
        }
        let mut any = false;
        for k in 0..loops.len() {
            let header = loops[k].header;
            let mut ways_in = tree.preds[header].iter().copied().filter(|&p| !loops[k].inside[p]);
            let (Some(from), None) = (ways_in.next(), ways_in.next()) else { continue };
            let mut before = match self.blocks[from].term {
                Some(Term::Br(_)) => Some(from),
                Some(Term::CondBr(_, t, f)) if (t == header) != (f == header) => None,
                _ => continue,
            };
            // The blocks that run whenever the loop is entered, up to the first call behind
            // which that is not sure any more.
            let mut sure = vec![false; self.blocks.len()];
            let mut at = header;
            loop {
                sure[at] = true;
                let ends = |i: &u32| matches!(self.insts[*i as usize].op, Op::Call(f, _) if self.ends_sure(&effects, f));
                if self.blocks[at].body.iter().any(ends) {
                    break;
                }
                match self.blocks[at].term {
                    Some(Term::Br(to)) if loops[k].inside[to] && !sure[to] && tree.preds[to].len() == 1 => at = to,
                    _ => break,
                }
            }
            let mut blocks: Vec<usize> = tree.order.iter().copied().filter(|&b| loops[k].inside[b]).collect();
            let mut each = vec![None; self.blocks.len()];
            if steps {
                blocks.iter().for_each(|&b| each[b] = Some(loops[k].back.iter().all(|&l| rules(&tree.above, b, l))));
                // (What those need of the loop is made in others of them: whatever rules one is one.)
                blocks.sort_by_key(|&b| each[b] == Some(false));
            }
            let mut reads = 0;
            loop {
                let mut moved = false;
                for &b in &blocks {
                    let mut sure = sure[b];
                    let body = std::mem::take(&mut self.blocks[b].body);
                    let mut kept = Vec::with_capacity(body.len());
                    for i in body {
                        if let Op::Call(f, _) = self.insts[i as usize].op {
                            sure &= !self.ends_sure(&effects, f);
                        }
                        let leaves = self.leaves(&effects, i, Stands { sure, each: each[b] }, every);
                        let size = if steps { taken[i as usize].count_ones().max(1) } else { 1 };
                        let mut goes = leaves == Leaves::Yes || leaves == Leaves::Read && reads + size <= most;
                        if goes {
                            let end = before.unwrap_or(from);
                            for_each_operand(&self.insts[i as usize].op, |v| {
                                if let V::Inst(o) = v {
                                    let d = made_in[o as usize];
                                    goes &= d != usize::MAX && !loops[k].inside[d] && rules(&tree.above, d, end);
                                }
                            });
                        }
                        if !goes {
                            kept.push(i);
                            continue;
                        }
                        let to = match before {
                            Some(to) => to,
                            None => {
                                let to = self.block_before(from, header, &mut tree, &mut loops, k);
                                before = Some(to);
                                to
                            }
                        };
                        if leaves == Leaves::Read {
                            reads += size;
                        }
                        self.blocks[to].body.push(i);
                        made_in[i as usize] = to;
                        moved = true;
                    }
                    self.blocks[b].body = kept;
                }
                any |= moved;
                if !moved {
                    break;
                }
            }
        }
        any
    }

    /// The loops of the module, for a count (`emit::census`).
    #[cfg(test)]
    pub(crate) fn loop_count(&self) -> usize {
        let tree = self.dominator_tree();
        let mut headers: Vec<usize> = Vec::new();
        for &b in &tree.order {
            headers.extend(successors(self.blocks[b].term).iter().filter(|&&s| rules(&tree.above, s, b)));
        }
        headers.sort_unstable();
        headers.dedup();
        headers.len()
    }
}
