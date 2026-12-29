// C4MESH. SPDX-License-Identifier: GPL-3.0-or-later
//! A mesh program's module made a vertex program's (docs/topics/core3-card.md "Mesh programs as vertex programs").
//!
//! Thread `n` of a group of the title's mesh programs writes vertex `n` and primitive `n` and nothing else: they are its vertex
//! programs, with the index buffer read in the program. The card starts such a group of 128 threads as one wave of 32, which
//! does its vertices in four rounds one after another. As a vertex program the body runs twice in a row for each corner of each
//! triangle: as the thread of the triangle, for the vertex the corner names, then as the thread of that vertex, for what it
//! writes. A culled triangle (its corners not three vertices) ends after the first with one position for all three corners. The
//! first does no more than the corners need: the title keeps a primitive's corners in a register that has held one of the vertex'
//! numbers, and on the way where the thread has no primitive it still does. No triangle that is drawn came that way.
//!
//! Refused, and the program stays a mesh program: outputs of a primitive, group memory, stores, reads of other lanes.
//!
//! **Lanes of several groups in one wave.** A mesh program's wave is of one group, a vertex program's of any. So nothing here
//! asks another lane: a first-lane read of what the whole group has alike is the lane's own value, and so is one that is compared
//! with it (a loop that takes the lanes of one value at a time: each lane goes round once, for itself). Any other (the group's
//! counts, read from the meshlet of the thread) is what thread 0 has there: the program runs a third time, before the others and
//! as thread 0, for these values alone. A descriptor picked by what is not the whole draw's says that lanes may pick others
//! (`NonUniformResourceIndex`).

use std::collections::{HashMap, HashSet};

use super::opt::{Effect, Tree};
use super::pairs::idoms;
use super::{Bin, Module, Op, Term, TypeDef, V, for_each_operand, map_operands, pred, successors};

type Why = &'static str;

// `dx.op` codes.
const STORE_OUTPUT: u32 = 5;
const BARRIER: i64 = 80;
const THREAD_ID: i64 = 93;
const GROUP_ID: i64 = 94;
const THREAD_ID_IN_GROUP: i64 = 95;
const FLAT_THREAD_ID: i64 = 96;
const REVERSE_BITS: i64 = 30;
const WAVE_READ_FIRST: i64 = 118;
const FROM_BINDING: i64 = 217;
const FROM_HEAP: i64 = 218;
const SET_COUNTS: i64 = 168;
const EMIT_INDICES: i64 = 169;
const PAYLOAD: i64 = 170;
const STORE_VERTEX: i64 = 171;
const STORE_PRIMITIVE: i64 = 172;

/// The export of a primitive that is not drawn.
const NO_PRIMITIVE: u32 = 0x8000_0000;

/// What an instruction of the mesh program is to the vertex program; one without: itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Is {
    /// The number of the thread, of the group; a coordinate that is always 0.
    Thread,
    Group,
    Zero,
    /// Nothing.
    Gone,
    /// The corners of the thread's own triangle; an output of its own vertex.
    Corners,
    Output,
}

/// What a mesh program is to the vertex program made of it.
pub(crate) struct OfMesh {
    /// Its instructions, those that are not themselves.
    is: HashMap<u32, Is>,
    /// First-lane reads that are the lane's own value, and that value.
    own: Vec<(u32, V)>,
    /// Those that are thread 0's.
    pub(super) led: Vec<(u32, V)>,
    /// Descriptors not every lane of a wave picks alike.
    apart: Vec<u32>,
    /// Joins the corners are made at, and the blocks from which no triangle that is drawn came to them.
    stale: Vec<(u32, usize)>,
    /// The first-lane reads that are compared with the lane's own value.
    #[cfg(test)]
    pub(super) compared: HashSet<u32>,
}

/// For whom a value is one and the same.
const DRAW: u8 = 0;
const GROUP: u8 = 1;
const THREAD: u8 = 2;

impl Module {
    /// Rewrites the module, whose block `start` holds only the values `vertex` (the number of the vertex drawn, three a thread) and
    /// `group`, and nothing branches to. The block it returns is a culled triangle's: it must write the position and end.
    pub(crate) fn unmesh(&mut self, of: OfMesh, start: usize, vertex: V, group: V) -> usize {
        let (zero, one, three) = (self.i32(0), self.i32(1), self.i32(3));
        let (thread, corner) = (self.bin(start, Bin::UDiv, vertex, three), self.bin(start, Bin::URem, vertex, three));
        let (tree, body) = self.begun(&of, start, [zero, group, zero]);
        // The vertex the corner names: the second copy, made first, of the program as it is. Its thread is set below.
        let block: HashMap<usize, usize> = body.iter().map(|&b| (b, self.new_block())).collect();
        let i32t = self.int(32);
        let named = self.phi(block[&start], i32t);
        self.copy_as(&body, &block, &of.is, [named, group, zero], true);

        let (join, corners, same) = self.triangle(&of, start, (&tree, &body), [thread, group, zero]);
        let (pick, none) = (self.new_block(), self.new_block());
        self.terminate(join, Term::CondBr(same, none, pick));
        let (first, second) = (self.cmp(pick, pred::EQ, corner, zero), self.cmp(pick, pred::EQ, corner, one));
        let other = self.select(pick, second, corners[1], corners[2]);
        let own = self.select(pick, first, corners[0], other);
        self.terminate(pick, Term::Br(block[&start]));
        self.set_phi(named, vec![(own, pick)]);
        none
    }

    /// Makes block `start` the entry, before the program of the blocks it returns, with its first-lane reads each lane's own (or
    /// thread 0's, who is `lead`). Nothing of it runs as any thread yet.
    fn begun(&mut self, of: &OfMesh, start: usize, lead: [V; 3]) -> (Tree, Vec<usize>) {
        let (zero, yes) = (self.i32(0), self.bool(true));
        for &(i, x) in of.own.iter().chain(&of.led) {
            self.insts[i as usize].op = Op::Bin(Bin::Or, x, zero);
        }
        for &i in &of.apart {
            if let Op::Call(_, args) = &mut self.insts[i as usize].op {
                args[3] = yes;
            }
        }
        self.enter_by(start);
        let tree = self.dominator_tree();
        let body: Vec<usize> = tree.order[1..].to_vec();
        if !of.led.is_empty() {
            self.lead(&of.led, &body, &tree, &of.is, lead);
        }
        (tree, body)
    }

    /// Makes block `start`, which nothing branches to, the entry, before what was; the block that was, which nothing branches to
    /// either, takes its number.
    fn enter_by(&mut self, start: usize) {
        self.blocks.swap(0, start);
        for inst in &mut self.insts {
            if let Op::Phi(from) = &mut inst.op {
                from.iter_mut().filter(|x| x.1 == 0).for_each(|x| x.1 = start);
            }
        }
        self.terminate(0, Term::Br(start));
    }

    /// The program of `body` itself, run as `ids` say (the thread, the group, 0), without what its vertex writes: the corners each
    /// block emits.
    fn run_as(&mut self, body: &[usize], is: &HashMap<u32, Is>, ids: [V; 3]) -> HashMap<usize, [V; 3]> {
        let id = |v: V| seen_as(is, v, ids);
        let mut made = HashMap::new();
        for &b in body {
            for i in std::mem::take(&mut self.blocks[b].body) {
                map_operands(&mut self.insts[i as usize].op, |v| *v = id(*v));
                match (is.get(&i), &self.insts[i as usize].op) {
                    (None, _) => self.blocks[b].body.push(i),
                    (Some(Is::Corners), Op::Call(_, args)) => _ = made.insert(b, [args[2], args[3], args[4]]),
                    _ => {}
                }
            }
            for p in self.blocks[b].phis.clone() {
                map_operands(&mut self.insts[p as usize].op, |v| *v = id(*v));
            }
            if let Some(Term::CondBr(c, t, f)) = self.blocks[b].term {
                self.terminate(b, Term::CondBr(id(c), t, f));
            }
        }
        made
    }

    /// The triangle of thread `ids[0]`: the program itself, for the corners its thread leaves. The block all its ways meet in, the
    /// corners there, and whether they are not three vertices.
    fn triangle(&mut self, of: &OfMesh, start: usize, (tree, body): (&Tree, &[usize]), ids: [V; 3]) -> (usize, [V; 3], V) {
        let (i32t, zero, past) = (self.int(32), self.i32(0), self.i32(NO_PRIMITIVE));
        for &(p, from) in &of.stale {
            let from = if from == 0 { start } else { from };
            if let Op::Phi(ways) = &mut self.insts[p as usize].op {
                ways.iter_mut().filter(|x| x.1 == from).for_each(|x| x.0 = past);
            }
        }
        let mut made = self.run_as(body, &of.is, ids);
        // (Corners of 0 where none were left before are what is there without them.)
        let first = |b: usize| made[&b] == [zero; 3] && !made.keys().any(|&a| a != b && self.reaches(a, b));
        let idle: Vec<usize> = made.keys().copied().filter(|&b| first(b)).collect();
        idle.iter().for_each(|b| _ = made.remove(b));
        let left = self.carried(body, tree, &made, [zero; 3], |b| b);
        let join = self.new_block();
        let ends: Vec<usize> = body.iter().copied().filter(|&b| matches!(self.blocks[b].term, Some(Term::Ret))).collect();
        let corners: [V; 3] = std::array::from_fn(|k| {
            let phi = self.phi(join, i32t);
            self.set_phi(phi, ends.iter().map(|b| (left[b][k], *b)).collect());
            phi
        });
        for &b in &ends {
            self.terminate(b, Term::Br(join));
        }
        let mut same = self.cmp(join, pred::EQ, corners[0], corners[1]);
        for (a, b) in [(1, 2), (2, 0)] {
            let two = self.cmp(join, pred::EQ, corners[a], corners[b]);
            same = self.bin(join, Bin::Or, same, two);
        }
        (join, corners, same)
    }

    /// What stands in `N` registers at the end of each block of `body`: `none` at first, what `made` says from the end of its blocks
    /// on. Where ways that leave other things there meet, a join is made in the block `to` names for that one.
    fn carried<const N: usize>(
        &mut self,
        body: &[usize],
        tree: &Tree,
        made: &HashMap<usize, [V; N]>,
        none: [V; N],
        to: impl Fn(usize) -> usize,
    ) -> HashMap<usize, [V; N]> {
        let types = none.map(|v| self.type_of(v));
        let mut joins = HashMap::<usize, [V; N]>::new();
        let mut stack: Vec<usize> = body.iter().copied().filter(|b| made.contains_key(b)).collect();
        while let Some(d) = stack.pop() {
            for &j in body {
                let meets = tree.preds[j].iter().any(|&p| p != 0 && under(tree, p, d)) && (j == d || !under(tree, j, d));
                if meets && !joins.contains_key(&j) {
                    joins.insert(j, types.map(|ty| self.phi(to(j), ty)));
                    if !made.contains_key(&j) {
                        stack.push(j);
                    }
                }
            }
        }
        // (A block comes after the one above it.)
        let mut left = HashMap::new();
        for b in body {
            let now = made.get(b).or(joins.get(b)).or(left.get(&tree.above[*b])).copied().unwrap_or(none);
            left.insert(*b, now);
        }
        for (j, phis) in joins {
            for (k, phi) in phis.into_iter().enumerate() {
                self.set_phi(phi, tree.preds[j].iter().map(|p| (left[p][k], to(*p))).collect());
            }
        }
        left
    }

    /// Fills the blocks `block` names with the program's of `body` where it runs as `ids` say (the thread, the group, 0), with what
    /// it writes only if `outputs`: the copy of each instruction.
    fn copy_as(&mut self, body: &[usize], block: &HashMap<usize, usize>, is: &HashMap<u32, Is>, ids: [V; 3], outputs: bool) -> HashMap<u32, u32> {
        let mut copy = HashMap::new();
        for &b in body {
            for i in [&self.blocks[b].phis[..], &self.blocks[b].body[..]].concat() {
                if is.get(&i).is_none_or(|&x| outputs && x == Is::Output) {
                    copy.insert(i, self.insts.len() as u32);
                    self.insts.push(self.insts[i as usize].clone());
                }
            }
        }
        let copied = |v: V| match seen_as(is, v, ids) {
            V::Inst(i) => V::Inst(copy.get(&i).copied().unwrap_or(i)),
            v => v,
        };
        let code = self.i32(STORE_OUTPUT);
        for &b in body {
            let to = block[&b];
            let copies = |list: &[u32]| -> Vec<u32> { list.iter().filter_map(|i| copy.get(i).copied()).collect() };
            let (phis, insts) = (copies(&self.blocks[b].phis), copies(&self.blocks[b].body));
            for &c in phis.iter().chain(&insts) {
                map_operands(&mut self.insts[c as usize].op, |v| *v = copied(*v));
                if let Op::Phi(from) = &mut self.insts[c as usize].op {
                    from.retain(|x| block.contains_key(&x.1));
                    from.iter_mut().for_each(|x| x.1 = block[&x.1]);
                }
            }
            for i in self.blocks[b].body.clone() {
                if outputs && is.get(&i) == Some(&Is::Output) {
                    self.output_of(copy[&i], code);
                }
            }
            self.blocks[to].phis.extend(phis);
            self.blocks[to].body = insts;
            self.blocks[to].term = self.blocks[b].term.map(|t| match t {
                Term::Br(t) => Term::Br(block[&t]),
                Term::CondBr(c, t, f) => Term::CondBr(copied(c), block[&t], block[&f]),
                Term::Ret => Term::Ret,
            });
        }
        copy
    }

    /// Runs the program of `body` as thread 0 (`ids`) between the entry and itself, and makes each first-lane read of `led` (in no
    /// loop) the value it has there. If thread 0 did not come by the read, the lane keeps its own.
    fn lead(&mut self, led: &[(u32, V)], body: &[usize], tree: &Tree, is: &HashMap<u32, Is>, ids: [V; 3]) {
        let block: HashMap<usize, usize> = body.iter().map(|&b| (b, self.new_block())).collect();
        let copy = self.copy_as(body, &block, is, ids, false);
        let ends: Vec<usize> = body.iter().copied().filter(|&b| matches!(self.blocks[b].term, Some(Term::Ret))).collect();
        let after = self.new_block();
        let (none, yes) = ([ids[2], self.bool(false)], self.bool(true));
        let types = none.map(|v| self.type_of(v));
        for &(i, x) in led {
            let Some(at) = body.iter().copied().find(|&b| self.blocks[b].body.contains(&i)) else { continue };
            // The value, and whether there is one.
            let left = self.carried(body, tree, &HashMap::from([(at, [V::Inst(copy[&i]), yes])]), none, |b| block[&b]);
            let mut first = left[&ends[0]];
            if ends.iter().any(|e| left[e] != first) {
                first = types.map(|ty| self.phi(after, ty));
                for (k, phi) in first.iter().enumerate() {
                    self.set_phi(*phi, ends.iter().map(|e| (left[e][k], block[e])).collect());
                }
            }
            self.insts[i as usize].op = match first {
                [v, got] if got == yes => Op::Bin(Bin::Or, v, ids[2]),
                [v, got] => Op::Select(got, v, x),
            };
        }
        for e in ends {
            self.terminate(block[&e], Term::Br(after));
        }
        self.terminate(after, Term::Br(body[0]));
        self.terminate(0, Term::Br(block[&body[0]]));
    }

    /// What the instructions of a mesh program are to the vertex program, or why it stays one.
    pub(crate) fn of_mesh(&self) -> Result<OfMesh, Why> {
        let (effects, reached) = (self.effects(), self.reached());
        let insts = || (0..self.blocks.len()).filter(|&b| reached[b]).flat_map(|b| &self.blocks[b].body).copied();
        let mut is = HashMap::new();
        for i in insts() {
            let first = match &self.insts[i as usize].op {
                Op::Call(_, args) => args.get(1).and_then(|&a| self.int_value(a)),
                _ => None,
            };
            is.insert(i, match (self.dx_code(i), first) {
                (Some(FLAT_THREAD_ID), _) | (Some(THREAD_ID_IN_GROUP), Some(0)) => Is::Thread,
                (Some(GROUP_ID), Some(0)) => Is::Group,
                (Some(GROUP_ID | THREAD_ID_IN_GROUP), Some(_)) => Is::Zero,
                (Some(BARRIER | SET_COUNTS), _) => Is::Gone,
                (Some(EMIT_INDICES), _) => Is::Corners,
                (Some(STORE_VERTEX), _) => Is::Output,
                _ => continue,
            });
        }
        let thread = |v: V| matches!(v, V::Inst(i) if is.get(&i) == Some(&Is::Thread));
        let tree = self.dominator_tree();
        let (mut past, mut stale) = (Vec::new(), Vec::new());
        for i in insts() {
            let op = &self.insts[i as usize].op;
            let mut memory = matches!(op, Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..));
            for_each_operand(op, |v| memory |= matches!(v, V::Global(g) if self.globals[g as usize].init.is_none()));
            if memory {
                return Err("group memory");
            }
            let Op::Call(f, args) = op else { continue };
            match is.get(&i) {
                Some(Is::Corners) if thread(args[1]) => {}
                // A primitive past the threads, which every program culls: it is not drawn.
                Some(Is::Corners) if args[2..5].iter().all(|&a| self.int_value(a) == Some(0)) => past.push(i),
                Some(Is::Corners) => return Err("a primitive that is not the thread's own"),
                Some(Is::Output) if !thread(args[5]) => return Err("a vertex that is not the thread's own"),
                Some(_) => {}
                None => match (self.dx_code(i), effects[*f as usize]) {
                    (Some(STORE_PRIMITIVE), _) => return Err("outputs of a primitive"),
                    (Some(THREAD_ID | PAYLOAD), _) => return Err("what only a mesh program has"),
                    (_, Effect::Writes) => return Err("a store"),
                    (code, Effect::Lanes) if code != Some(WAVE_READ_FIRST) => return Err("other lanes"),
                    _ => {}
                },
            }
        }
        for i in past {
            is.insert(i, Is::Gone);
        }
        let mut compared = HashSet::new();
        for i in insts() {
            if let Op::Cmp(pred::EQ | pred::NE, a, b) = self.insts[i as usize].op {
                let mut firsts = Vec::new();
                if self.alike(a, b, &mut firsts, 6) {
                    compared.extend(firsts);
                }
            }
        }
        let of = self.shared_by(&is, &compared, &reached).ok_or("a block that never comes to an end")?;
        let class = |v: V| if let V::Inst(i) = v { of[i as usize] } else { DRAW };
        let (mut own, mut led, mut apart) = (Vec::new(), Vec::new(), Vec::new());
        for (b, &i) in (0..self.blocks.len()).filter(|&b| reached[b]).flat_map(|b| self.blocks[b].body.iter().map(move |i| (b, i))) {
            let Op::Call(_, args) = &self.insts[i as usize].op else { continue };
            match self.dx_code(i) {
                Some(WAVE_READ_FIRST) => {
                    let x = args[1];
                    if self.type_of(x) != self.insts[i as usize].ty || self.int_type(x) != Some(32) {
                        return Err("a first-lane read of another type");
                    }
                    if class(x) != THREAD || compared.contains(&i) {
                        own.push((i, x));
                    } else if self.reaches(b, b) {
                        return Err("the first lane's value, round by round");
                    } else {
                        led.push((i, x));
                    }
                }
                Some(FROM_BINDING) if class(args[2]) != DRAW => return Err("a bound view picked by what is not the draw's"),
                Some(FROM_HEAP) if class(args[1]) != DRAW && self.int_value(args[3]) == Some(0) => apart.push(i),
                Some(EMIT_INDICES) if is.get(&i) == Some(&Is::Corners) => self.stale(b, &args[2..5], &tree, &mut stale),
                _ => {}
            }
        }
        #[cfg(test)]
        super::sameness::LANES.set([own.len(), led.len(), apart.len()]);
        Ok(OfMesh {
            is,
            own,
            led,
            apart,
            stale,
            #[cfg(test)]
            compared,
        })
    }

    /// Adds the ways into joins the `corners` a triangle leaves in block `e` are made at that a thread takes only if it is past a
    /// count, where `e` runs only for those below the same count (the lane's own, or the group's by a first-lane read, which the
    /// title takes for one: a thread's own finds it its vertex).
    fn stale(&self, e: usize, corners: &[V], tree: &Tree, stale: &mut Vec<(u32, usize)>) {
        let drawn: Vec<(V, V)> = self.below(&self.known_at(tree, e, 0)).into_iter().filter(|x| x.2).map(|x| (x.0, x.1)).collect();
        if drawn.is_empty() {
            return;
        }
        let at: HashMap<u32, usize> = tree.order.iter().flat_map(|&b| self.blocks[b].phis.iter().map(move |&p| (p, b))).collect();
        let (mut seen, mut stack) = (HashSet::new(), corners.to_vec());
        while let Some(v) = stack.pop() {
            let V::Inst(i) = v else { continue };
            if !seen.insert(i) {
                continue;
            }
            match &self.insts[i as usize].op {
                Op::Phi(from) => {
                    let Some(&j) = at.get(&i) else { continue };
                    let whole = self.int_type(v) == Some(32) && !self.reaches(j, j);
                    for &(v, a) in from.iter().filter(|x| tree.above[x.1] != usize::MAX) {
                        let mut said = self.known_at(tree, a, tree.above[j]);
                        if let Some(Term::CondBr(c, t, f)) = self.blocks[a].term
                            && t != f
                        {
                            self.says(c, t == j, &mut said);
                        }
                        if whole && self.below(&said).iter().any(|&(t, n, holds)| !holds && drawn.contains(&(t, n))) {
                            stale.push((i, a));
                        } else {
                            stack.push(v);
                        }
                    }
                }
                op @ (Op::Bin(..) | Op::Cast(..) | Op::Cmp(..) | Op::Select(..)) => for_each_operand(op, |v| stack.push(v)),
                _ => {}
            }
        }
    }

    /// The conditions the branches above block `b`, up to `top`, went by to come to it, and what each was.
    fn known_at(&self, tree: &Tree, mut b: usize, top: usize) -> Vec<(V, bool)> {
        let mut said = Vec::new();
        while b != top && tree.above[b] != b {
            if let [p] = tree.preds[b][..]
                && let Some(Term::CondBr(c, t, f)) = self.blocks[p].term
                && t != f
            {
                self.says(c, t == b, &mut said);
            }
            b = tree.above[b];
        }
        said
    }

    /// Condition `c` was `truth`, and so was what it says of those it is made of.
    fn says(&self, c: V, truth: bool, said: &mut Vec<(V, bool)>) {
        said.push((c, truth));
        let V::Inst(i) = c else { return };
        let is = |v: V, want: bool| self.int_value(v).is_some_and(|k| (k != 0) == want);
        match self.insts[i as usize].op {
            Op::Bin(Bin::And, a, b) if truth => [a, b].into_iter().for_each(|v| self.says(v, true, said)),
            Op::Bin(Bin::Or, a, b) if !truth => [a, b].into_iter().for_each(|v| self.says(v, false, said)),
            Op::Bin(Bin::Xor, a, b) if is(b, true) => self.says(a, !truth, said),
            // One arm would have been the other thing: it was the other arm.
            Op::Select(c, a, b) if is(b, !truth) => {
                self.says(c, true, said);
                self.says(a, truth, said);
            }
            Op::Select(c, a, b) if is(a, !truth) => {
                self.says(c, false, said);
                self.says(b, truth, said);
            }
            _ => {}
        }
    }

    /// What `said` says of whole numbers without a sign: whether the first is below the second, first-lane reads as what they read.
    fn below(&self, said: &[(V, bool)]) -> Vec<(V, V, bool)> {
        let read = |v: V| match v {
            V::Inst(i) if self.dx_code(i) == Some(WAVE_READ_FIRST) => match &self.insts[i as usize].op {
                Op::Call(_, args) => args[1],
                _ => v,
            },
            _ => v,
        };
        let of = |&(c, truth): &(V, bool)| {
            let V::Inst(i) = c else { return None };
            let (a, b, holds) = match self.insts[i as usize].op {
                Op::Cmp(pred::IULT, a, b) => (a, b, truth),
                Op::Cmp(pred::IUGT, a, b) => (b, a, truth),
                Op::Cmp(pred::IUGE, a, b) => (a, b, !truth),
                Op::Cmp(pred::IULE, a, b) => (b, a, !truth),
                _ => return None,
            };
            Some((read(a), read(b), holds))
        };
        said.iter().filter_map(of).collect()
    }

    /// The bits of a constant turned round are a constant (the title makes its undrawn primitive so).
    pub(crate) fn reverse_constants(&mut self) {
        for i in 0..self.insts.len() as u32 {
            if self.dx_code(i) != Some(REVERSE_BITS) {
                continue;
            }
            let Op::Call(_, args) = &self.insts[i as usize].op else { continue };
            if let (Some(k), Some(32)) = (self.int_value(args[1]), self.int_type(args[1])) {
                let (k, zero) = (self.i32((k as u32).reverse_bits()), self.i32(0));
                self.insts[i as usize].op = Op::Bin(Bin::Or, k, zero);
            }
        }
    }

    /// Whether `a` and `b` are one value but for first-lane reads, which count as what they read; `firsts`: those that stand on one
    /// side against the lane's own value. (Two numbers are compared as one of 64 bits.)
    fn alike(&self, a: V, b: V, firsts: &mut Vec<u32>, depth: u32) -> bool {
        let first = |v: V| match v {
            V::Inst(i) if self.dx_code(i) == Some(WAVE_READ_FIRST) => match &self.insts[i as usize].op {
                Op::Call(_, args) => Some((i, args[1])),
                _ => None,
            },
            _ => None,
        };
        if a == b {
            return true;
        }
        let (a, b) = match (first(a), first(b)) {
            (Some((_, x)), Some((_, y))) => (x, y),
            (Some((i, x)), None) => {
                firsts.push(i);
                (x, b)
            }
            (None, Some((i, x))) => {
                firsts.push(i);
                (a, x)
            }
            (None, None) => (a, b),
        };
        if a == b {
            return true;
        }
        let (V::Inst(i), V::Inst(j)) = (a, b) else { return false };
        let (i, j) = (&self.insts[i as usize], &self.insts[j as usize]);
        depth > 0
            && i.ty == j.ty
            && match (&i.op, &j.op) {
                (&Op::Bin(k, a, b), &Op::Bin(l, c, d)) => k == l && self.alike(a, c, firsts, depth - 1) && self.alike(b, d, firsts, depth - 1),
                (&Op::Cast(k, a), &Op::Cast(l, b)) => k == l && self.alike(a, b, firsts, depth - 1),
                _ => false,
            }
    }

    /// Whether a way of one branch or more leads from block `a` to `b`.
    fn reaches(&self, a: usize, b: usize) -> bool {
        let (mut seen, mut stack) = (vec![false; self.blocks.len()], vec![a]);
        while let Some(x) = stack.pop() {
            for &s in successors(self.blocks[x].term).iter() {
                if s == b {
                    return true;
                }
                if !std::mem::replace(&mut seen[s], true) {
                    stack.push(s);
                }
            }
        }
        false
    }

    fn int_type(&self, v: V) -> Option<u32> {
        match self.types[self.type_of(v).0 as usize] {
            TypeDef::Int(bits) => Some(bits),
            _ => None,
        }
    }

    /// Per instruction, for whom its value is one and the same ([`DRAW`], [`GROUP`], [`THREAD`]): as few as any it is made of; a
    /// join's also as few as the conditions that say which way it was come by. (A loop that lanes leave at different rounds has its
    /// exit's condition among those of its head, so what goes round in it, and is read behind it, counts as theirs.) A read is
    /// its address': the program writes no memory. A first-lane read is the group's at most, but for those `compared` with the
    /// lane's own value, which are that. None if a block never comes to an end.
    fn shared_by(&self, is: &HashMap<u32, Is>, compared: &HashSet<u32>, reached: &[bool]) -> Option<Vec<u8>> {
        let (_, says) = self.ways(reached)?;
        let tree = self.dominator_tree();
        // A branch with `b` wholly in one of its arms does not say which way `b` was come by, only whether it was.
        let aside = |a: usize, b: usize| successors(self.blocks[a].term).iter().any(|&s| tree.preds[s].len() == 1 && under(&tree, b, s));
        let mut asks: HashMap<usize, Vec<V>> = HashMap::new();
        for &b in tree.order.iter().filter(|&&b| !self.blocks[b].phis.is_empty()) {
            let (mut seen, mut stack) = (vec![false; self.blocks.len()], tree.preds[b].clone());
            let mut branches = tree.preds[b].clone();
            while let Some(x) = stack.pop() {
                if !std::mem::replace(&mut seen[x], true) {
                    branches.extend(&says[x]);
                    stack.extend(&says[x]);
                }
            }
            branches.sort_unstable();
            branches.dedup();
            asks.insert(b, branches.into_iter().filter(|&a| !aside(a, b)).filter_map(|a| match self.blocks[a].term {
                Some(Term::CondBr(c, ..)) => Some(c),
                _ => None,
            }).collect());
        }
        let mut of = vec![DRAW; self.insts.len()];
        loop {
            let mut changed = false;
            for &b in &tree.order {
                for (k, &i) in self.blocks[b].phis.iter().chain(&self.blocks[b].body).enumerate() {
                    let mut now = match is.get(&i) {
                        Some(Is::Thread) => THREAD,
                        Some(Is::Group) => GROUP,
                        _ => DRAW,
                    };
                    let mut add = |v: V| if let V::Inst(i) = v { now = now.max(of[i as usize]) };
                    if !is.contains_key(&i) {
                        for_each_operand(&self.insts[i as usize].op, &mut add);
                        if k < self.blocks[b].phis.len() {
                            asks[&b].iter().copied().for_each(&mut add);
                        }
                    }
                    if self.dx_code(i) == Some(WAVE_READ_FIRST) && !compared.contains(&i) {
                        now = now.min(GROUP);
                    }
                    changed |= std::mem::replace(&mut of[i as usize], now) != now;
                }
            }
            if !changed {
                return Some(of);
            }
        }
    }

    /// Per reached block the block all its ways meet in again (the number of blocks: the end), and the branches that say whether
    /// it runs. None if a block never comes to an end.
    #[allow(clippy::type_complexity)]
    fn ways(&self, reached: &[bool]) -> Option<(Vec<usize>, Vec<Vec<usize>>)> {
        let n = self.blocks.len();
        let blocks = || (0..n).filter(|&b| reached[b]);
        // The ways back from the end, block `n`.
        let mut back = vec![Vec::new(); n + 1];
        for b in blocks() {
            let to = successors(self.blocks[b].term);
            to.iter().for_each(|&s| back[s].push(b));
            if to.is_empty() {
                back[n].push(b);
            }
        }
        let after = idoms(&back, n);
        if blocks().any(|b| after[b] == usize::MAX) {
            return None;
        }
        let mut says = vec![Vec::new(); n + 1];
        for b in blocks() {
            if let Some(Term::CondBr(_, t, f)) = self.blocks[b].term {
                for mut s in [t, f] {
                    while s != after[b] {
                        says[s].push(b);
                        s = after[s];
                    }
                }
            }
        }
        Some((after, says))
    }

    /// Instruction `i`, an output of a mesh program's vertex, as a vertex program's (`code`: its number).
    fn output_of(&mut self, i: u32, code: V) {
        let Op::Call(f, mut args) = self.insts[i as usize].op.clone() else { return };
        let func = &self.funcs[f as usize];
        let (name, attr) = (func.name.replace("storeVertexOutput", "storeOutput"), func.attr);
        let TypeDef::Func(ret, mut params) = self.types[func.ty.0 as usize].clone() else { return };
        params.pop();
        args.pop();
        args[0] = code;
        let ty = self.func_ty(ret, params);
        self.ptr(ty);
        if let V::Func(f) = self.function(&name, ty, attr, false) {
            self.insts[i as usize].op = Op::Call(f, args);
        }
    }

    /// Leaves out every branch that nothing with an effect depends on, straight to where its ways meet, and what only such
    /// branches read: half of what each of [`Self::unmesh`]'s copies does is for the other. A loop with nothing in it goes with
    /// its branches (the title's loops end). Nothing, if a block never comes to an end.
    pub(crate) fn drop_idle(&mut self) {
        let (n, effects) = (self.blocks.len(), self.effects());
        let reached = self.reached();
        let blocks: Vec<usize> = (0..n).filter(|&b| reached[b]).collect();
        let Some((after, says)) = self.ways(&reached) else { return };
        let mut of = vec![usize::MAX; self.insts.len()];
        for &b in &blocks {
            self.blocks[b].phis.iter().chain(&self.blocks[b].body).for_each(|&i| of[i as usize] = b);
        }
        let (mut live, mut runs, mut asks) = (vec![false; self.insts.len()], vec![false; n + 1], vec![false; n]);
        let mut insts: Vec<u32> = blocks.iter().flat_map(|&b| &self.blocks[b].body).copied().filter(|&i| self.has_effect(&effects, i)).collect();
        let mut needed: Vec<usize> = Vec::new();
        insts.iter().for_each(|&i| live[i as usize] = true);
        loop {
            if let Some(i) = insts.pop() {
                needed.push(of[i as usize]);
                let mut more = Vec::new();
                for_each_operand(&self.insts[i as usize].op, |v| more.push(v));
                if let Op::Phi(from) = &self.insts[i as usize].op {
                    for &(_, b) in from.iter().filter(|x| reached[x.1]) {
                        needed.push(b);
                        // Which way it came by is what it says.
                        asks_at(self, b, &mut asks, &mut more);
                    }
                }
                more.into_iter().for_each(|v| wanted(v, &mut live, &mut insts));
            } else if let Some(b) = needed.pop() {
                if std::mem::replace(&mut runs[b], true) {
                    continue;
                }
                let mut more = Vec::new();
                for &a in &says[b] {
                    needed.push(a);
                    asks_at(self, a, &mut asks, &mut more);
                }
                more.into_iter().for_each(|v| wanted(v, &mut live, &mut insts));
            } else {
                break;
            }
        }
        for &b in &blocks {
            let blk = &mut self.blocks[b];
            blk.phis.retain(|&i| live[i as usize]);
            blk.body.retain(|&i| live[i as usize]);
            if matches!(blk.term, Some(Term::CondBr(..))) && !asks[b] {
                blk.term = Some(if after[b] == n { Term::Ret } else { Term::Br(after[b]) });
            }
        }
        // (A join kept has every way it had: a branch on one of them is kept.)
        let reached = self.reached();
        for b in 0..n {
            if !reached[b] {
                (self.blocks[b].phis, self.blocks[b].body) = (Vec::new(), Vec::new());
            }
        }
    }
}

/// `v` of a mesh program where it runs as thread, in group and with the 0 of `ids`.
fn seen_as(is: &HashMap<u32, Is>, v: V, [thread, group, zero]: [V; 3]) -> V {
    match v {
        V::Inst(i) => match is.get(&i) {
            Some(Is::Thread) => thread,
            Some(Is::Group) => group,
            Some(Is::Zero) => zero,
            _ => v,
        },
        _ => v,
    }
}

/// Whether every way to `b` passes `top`.
fn under(tree: &Tree, mut b: usize, top: usize) -> bool {
    while b != top && tree.above[b] != b {
        b = tree.above[b];
    }
    b == top
}

/// The branch at the end of `b` is needed, and its condition `more`.
fn asks_at(m: &Module, b: usize, asks: &mut [bool], more: &mut Vec<V>) {
    if let Some(Term::CondBr(c, ..)) = m.blocks[b].term
        && !std::mem::replace(&mut asks[b], true)
    {
        more.push(c);
    }
}

fn wanted(v: V, live: &mut [bool], insts: &mut Vec<u32>) {
    if let V::Inst(i) = v
        && !std::mem::replace(&mut live[i as usize], true)
    {
        insts.push(i);
    }
}
