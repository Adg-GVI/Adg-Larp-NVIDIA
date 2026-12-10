//! A small writer of AVM2 bytecode (ABC) blocks: constant pools, methods,
//! classes and scripts, as much as our own movies need ([`super::library`]:
//! one class per icon; [`super::meter`]: one class with one method).
//!
//! Ported from truekeys' `build_icon_library.py` and `build_meter_movie.py`
//! (MIT, crates/larp-controls/LICENSE-MIT).

const PACKAGE: u8 = 0x16;
const QNAME: u8 = 0x07;
const MULTINAME_L: u8 = 0x1B;

pub(super) fn u30(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

struct Method {
    params: u32,
    stack: u32,
    locals: u32,
    init_scope: u32,
    max_scope: u32,
    code: Vec<u8>,
}

struct Class {
    name: u32,
    base: u32,
    sealed: bool,
    iinit: u32,
    cinit: u32,
    /// Instance methods: name, method.
    methods: Vec<(u32, u32)>,
    /// Static constants of type Class: name.
    statics: Vec<u32>,
    script: u32,
}

/// How a class is made ([`Abc::define`]).
#[derive(Default)]
pub(super) struct Definition<'a> {
    /// Adds and takes new properties at run time.
    pub dynamic: bool,
    /// (name, method index) of its instance methods.
    pub methods: Vec<(u32, u32)>,
    /// Public static constants, each holding a class: (name, class).
    pub statics: Vec<(String, &'a str)>,
}

#[derive(Default)]
pub(super) struct Abc {
    strings: Vec<Vec<u8>>,
    namespaces: Vec<u32>,
    ns_sets: Vec<u32>,
    multinames: Vec<(u8, u32, u32)>,
    methods: Vec<Method>,
    classes: Vec<Class>,
}

/// The index (from 1) of `e` in `pool`, added if it is new.
fn at<T: PartialEq>(pool: &mut Vec<T>, e: T) -> u32 {
    let i = pool.iter().position(|x| *x == e).unwrap_or_else(|| {
        pool.push(e);
        pool.len() - 1
    });
    i as u32 + 1
}

impl Abc {
    pub fn string(&mut self, s: &str) -> u32 {
        at(&mut self.strings, s.as_bytes().to_vec())
    }

    fn namespace(&mut self, package: &str) -> u32 {
        let s = self.string(package);
        at(&mut self.namespaces, s)
    }

    /// `pkg.Name` (or `Name`) as a qualified name.
    pub fn name(&mut self, full: &str) -> u32 {
        let (package, name) = full.rsplit_once('.').unwrap_or(("", full));
        let ns = self.namespace(package);
        let name = self.string(name);
        at(&mut self.multinames, (QNAME, ns, name))
    }

    /// A name taken from the stack, in the public namespace (`a[i]`).
    pub fn index_name(&mut self) -> u32 {
        let ns = self.namespace("");
        let set = at(&mut self.ns_sets, ns);
        at(&mut self.multinames, (MULTINAME_L, set, 0))
    }

    pub fn method(&mut self, code: Vec<u8>, params: u32, stack: u32, locals: u32, scopes: (u32, u32)) -> u32 {
        self.methods.push(Method { params, stack, locals, init_scope: scopes.0, max_scope: scopes.1, code });
        self.methods.len() as u32 - 1
    }

    /// Class `full` extending the last of `chain` (every ancestor from
    /// Object down, all built in or defined here). Its instances do nothing
    /// of their own but construct their base.
    pub fn define(&mut self, full: &str, chain: &[&str], definition: Definition) {
        let depth = chain.len() as u32;
        let (name, base) = (self.name(full), self.name(chain.last().copied().unwrap_or("Object")));
        // this, pushscope; this, constructsuper 0; return.
        let iinit = self.method(vec![0xD0, 0x30, 0xD0, 0x49, 0x00, 0x47], 0, 1, 1, (depth + 3, depth + 4));
        let mut code = vec![0xD0, 0x30];
        let mut statics = Vec::new();
        for (constant, held) in &definition.statics {
            let constant = self.name(constant);
            let held = self.name(held);
            // findproperty, getlex, initproperty.
            code.push(0x5E);
            u30(&mut code, constant);
            code.push(0x60);
            u30(&mut code, held);
            code.push(0x68);
            u30(&mut code, constant);
            self.name("Class");
            statics.push(constant);
        }
        code.push(0x47);
        let stack = if statics.is_empty() { 1 } else { 2 };
        let cinit = self.method(code, 0, stack, 1, (depth + 2, depth + 3));
        // The script that makes it: its ancestors on the scope chain, then
        // newclass and the property that publishes it.
        let mut code = vec![0xD0, 0x30, 0x65, 0x00];
        for ancestor in chain {
            let ancestor = self.name(ancestor);
            code.push(0x60);
            u30(&mut code, ancestor);
            code.push(0x30);
        }
        code.push(0x60);
        u30(&mut code, base);
        code.push(0x58);
        u30(&mut code, self.classes.len() as u32);
        code.extend(std::iter::repeat_n(0x1D, chain.len()));
        code.push(0x68);
        u30(&mut code, name);
        code.push(0x47);
        let script = self.method(code, 0, 2, 1, (1, depth + 2));
        let sealed = !definition.dynamic;
        self.classes.push(Class { name, base, sealed, iinit, cinit, methods: definition.methods, statics, script });
    }

    pub fn bytes(&mut self) -> Vec<u8> {
        let class_type = if self.classes.iter().any(|c| !c.statics.is_empty()) { self.name("Class") } else { 0 };
        let mut o = vec![16, 0, 46, 0]; // minor 16, major 46
        o.extend([0, 0, 0]); // no ints, uints, doubles
        let count = |o: &mut Vec<u8>, n: usize| u30(o, if n == 0 { 0 } else { n as u32 + 1 });
        count(&mut o, self.strings.len());
        for s in &self.strings {
            u30(&mut o, s.len() as u32);
            o.extend(s);
        }
        count(&mut o, self.namespaces.len());
        for &s in &self.namespaces {
            o.push(PACKAGE);
            u30(&mut o, s);
        }
        count(&mut o, self.ns_sets.len());
        for &ns in &self.ns_sets {
            u30(&mut o, 1);
            u30(&mut o, ns);
        }
        count(&mut o, self.multinames.len());
        for &(kind, a, b) in &self.multinames {
            o.push(kind);
            u30(&mut o, a);
            if kind == QNAME {
                u30(&mut o, b);
            }
        }
        u30(&mut o, self.methods.len() as u32);
        for m in &self.methods {
            u30(&mut o, m.params);
            // Any type returned, any taken, no name, no flags.
            o.extend(std::iter::repeat_n(0, 3 + m.params as usize));
        }
        u30(&mut o, 0); // no metadata
        u30(&mut o, self.classes.len() as u32);
        for c in &self.classes {
            u30(&mut o, c.name);
            u30(&mut o, c.base);
            o.push(u8::from(c.sealed));
            u30(&mut o, 0);
            u30(&mut o, c.iinit);
            u30(&mut o, c.methods.len() as u32);
            for (i, &(name, method)) in c.methods.iter().enumerate() {
                u30(&mut o, name);
                o.push(1); // a method
                u30(&mut o, i as u32 + 1);
                u30(&mut o, method);
            }
        }
        for c in &self.classes {
            u30(&mut o, c.cinit);
            u30(&mut o, c.statics.len() as u32);
            for (i, &name) in c.statics.iter().enumerate() {
                u30(&mut o, name);
                o.push(6); // a constant
                u30(&mut o, i as u32 + 1);
                u30(&mut o, class_type);
                u30(&mut o, 0);
            }
        }
        u30(&mut o, self.classes.len() as u32);
        for (i, c) in self.classes.iter().enumerate() {
            u30(&mut o, c.script);
            u30(&mut o, 1);
            u30(&mut o, c.name);
            o.push(4); // a class
            u30(&mut o, 0);
            u30(&mut o, i as u32);
        }
        u30(&mut o, self.methods.len() as u32);
        for (i, m) in self.methods.iter().enumerate() {
            for v in [i as u32, m.stack, m.locals, m.init_scope, m.max_scope, m.code.len() as u32] {
                u30(&mut o, v);
            }
            o.extend(&m.code);
            o.extend([0, 0]); // no exceptions, no traits
        }
        o
    }
}

/// Bytecode with labels (a branch's offset is counted from the next
/// instruction, 24 bits signed).
#[derive(Default)]
pub(super) struct Code {
    bytes: Vec<u8>,
    labels: Vec<(&'static str, usize)>,
    branches: Vec<(usize, &'static str)>,
}

impl Code {
    pub fn op(&mut self, bytes: &[u8]) -> &mut Code {
        self.bytes.extend_from_slice(bytes);
        self
    }

    /// An instruction with one u30 operand.
    pub fn with(&mut self, op: u8, operand: u32) -> &mut Code {
        self.bytes.push(op);
        u30(&mut self.bytes, operand);
        self
    }

    /// callproperty / callpropvoid: a name and a count of arguments.
    pub fn call(&mut self, op: u8, name: u32, arguments: u32) -> &mut Code {
        self.with(op, name);
        u30(&mut self.bytes, arguments);
        self
    }

    /// Names this place; `back`: a branch comes back to it (it needs the
    /// `label` instruction).
    pub fn label(&mut self, name: &'static str, back: bool) -> &mut Code {
        self.labels.push((name, self.bytes.len()));
        if back {
            self.bytes.push(0x09);
        }
        self
    }

    pub fn branch(&mut self, op: u8, to: &'static str) -> &mut Code {
        self.bytes.push(op);
        self.branches.push((self.bytes.len(), to));
        self.bytes.extend([0; 3]);
        self
    }

    pub fn done(mut self) -> Vec<u8> {
        for (from, to) in self.branches {
            let place = self.labels.iter().find(|l| l.0 == to).map_or(from + 3, |l| l.1);
            let offset = (place as i32 - (from as i32 + 3)).to_le_bytes();
            self.bytes[from..from + 3].copy_from_slice(&offset[..3]);
        }
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_seven_bits_a_byte() {
        let n = |v| {
            let mut o = Vec::new();
            u30(&mut o, v);
            o
        };
        assert_eq!((n(0), n(127), n(128), n(300)), (vec![0], vec![0x7F], vec![0x80, 1], vec![0xAC, 2]));
    }

    #[test]
    fn branches_reach_their_labels() {
        let mut c = Code::default();
        c.branch(0x10, "end").label("top", true).op(&[0x02]).branch(0x15, "top").label("end", false).op(&[0x47]);
        let b = c.done();
        // Over the six bytes between; and back from the end to the label.
        assert_eq!(b, [0x10, 6, 0, 0, 0x09, 0x02, 0x15, 0xFA, 0xFF, 0xFF, 0x47]);
    }
}
