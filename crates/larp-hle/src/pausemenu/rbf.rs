//! C3MENU3: the title's binary form of an XML file ("RBF0", its `.zmt` files), read into a tree and written back.
//!
//! As the title's own reader takes it (`FUN_14128be20`, `FUN_1451d2070`, `FUN_1453eb1d0`): four letters, then records
//! that begin with 16 bits, the low 12 a name's number and the high 4 a kind. A number one past the last name is a new
//! name, and its letters follow. Kind 0 opens an element: two numbers the title does not use, how many attributes, and
//! them. The kinds 1 to 5 are a child that is one value. Kind 15 is no name: 0xFFFF closes the element, 0xFFFD is text,
//! 0xFFFC bytes to skip, 0xFFFB the version (1: whole and broken numbers have eight bytes, else four).
//!
//! What this does not know is an error, never a guess. [`write`] numbers the names in the order they first come, as the
//! files do: a file read and written is the same bytes.

const MAGIC: &[u8; 4] = b"RBF0";
const CLOSE: u16 = 0xFFFF;
const TEXT: u16 = 0xFFFD;
const SKIP: u16 = 0xFFFC;
const VERSION: u16 = 0xFFFB;
/// The kind of a record that names nothing.
const NO_NAME: u16 = 15;
/// Names have 12 bits.
const NAMES: usize = 0xFFF;
/// Deeper than any file of the title's by half.
const DEPTH: usize = 64;

const WHOLE: u8 = 1;
const TRUE: u8 = 2;
const FALSE: u8 = 3;
const BROKEN: u8 = 4;
const VECTOR: u8 = 5;
const LETTERS: u8 = 6;

/// A name with a value, whose bytes are kept as they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub name: String,
    pub kind: u8,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Element),
    Value(Value),
    /// The text with the 0 it ends in.
    Text(Vec<u8>),
    Skipped(Vec<u8>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub name: String,
    /// The two numbers the title reads past.
    unused: [u16; 2],
    pub attributes: Vec<Value>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    version: Option<u16>,
    pub root: Element,
}

impl Element {
    pub fn new(name: &str) -> Self {
        Element { name: name.into(), ..Default::default() }
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            _ => None,
        })
    }

    /// An attribute that is letters.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        let a = self.attributes.iter().find(|a| a.name == name && a.kind == LETTERS)?;
        std::str::from_utf8(&a.bytes).ok()
    }

    /// The element's text, if text is all it holds.
    pub fn text(&self) -> Option<&str> {
        match self.children.as_slice() {
            [Node::Text(t)] => std::str::from_utf8(t.strip_suffix(&[0])?).ok(),
            _ => None,
        }
    }

    pub fn set_text(&mut self, text: &str) {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        self.children = vec![Node::Text(bytes)];
    }
}

#[cfg(test)]
pub fn letters(name: &str, value: &str) -> Value {
    Value { name: name.into(), kind: LETTERS, bytes: value.into() }
}

#[cfg(test)]
pub fn file(root: Element) -> File {
    File { version: Some(1), root }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    names: Vec<String>,
    wide: bool,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&end| end <= self.data.len());
        let end = end.ok_or_else(|| format!("{n} bytes at {} of {}", self.at, self.data.len()))?;
        let bytes = &self.data[self.at..end];
        self.at = end;
        Ok(bytes)
    }

    fn number(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    /// Bytes with their count in front.
    fn counted(&mut self) -> Result<Vec<u8>, String> {
        let b = self.take(4)?;
        let n = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let n = usize::try_from(n).map_err(|_| format!("{n} bytes at {}", self.at))?;
        Ok(self.take(n)?.to_vec())
    }

    /// The name and the kind a record begins with.
    fn name(&mut self, tag: u16) -> Result<(String, u8), String> {
        let (index, kind) = (usize::from(tag & 0xFFF), tag >> 12);
        if kind == NO_NAME {
            return Err(format!("a record {tag:#x} at {}", self.at));
        }
        if index == self.names.len() {
            let n = usize::from(self.number()?);
            let name = std::str::from_utf8(self.take(n)?).map_err(|_| format!("a name at {}", self.at))?;
            self.names.push(name.into());
        }
        let name = self.names.get(index).ok_or_else(|| format!("name {index} of {} at {}", self.names.len(), self.at))?;
        Ok((name.clone(), kind as u8))
    }

    fn value(&mut self, (name, kind): (String, u8)) -> Result<Value, String> {
        let n = match kind {
            WHOLE | BROKEN => {
                if self.wide {
                    8
                } else {
                    4
                }
            }
            TRUE | FALSE => 0,
            VECTOR => 12,
            LETTERS => usize::from(self.number()?),
            _ => return Err(format!("a value of kind {kind} at {}", self.at)),
        };
        Ok(Value { name, kind, bytes: self.take(n)?.to_vec() })
    }

    /// The rest of an element's head, its name being read.
    fn open(&mut self, name: String) -> Result<Element, String> {
        let unused = [self.number()?, self.number()?];
        let count = self.number()?;
        let mut attributes = Vec::new();
        for _ in 0..count {
            let tag = self.number()?;
            let name = self.name(tag)?;
            attributes.push(self.value(name)?);
        }
        Ok(Element { name, unused, attributes, children: Vec::new() })
    }
}

/// The tree of a file and how many of its bytes it takes: as the title does, what follows the root is not looked at.
pub fn read(data: &[u8]) -> Result<(File, usize), String> {
    let mut r = Reader { data, at: 0, names: Vec::new(), wide: false };
    if r.take(4)? != MAGIC {
        return Err("not an RBF0 file".into());
    }
    let mut version = None;
    let mut open: Vec<Element> = Vec::new();
    loop {
        let tag = r.number()?;
        let node = match tag {
            VERSION if open.is_empty() && version.is_none() => {
                let v = r.number()?;
                r.wide = v == 1;
                version = Some(v);
                continue;
            }
            TEXT => Node::Text(r.counted()?),
            SKIP => Node::Skipped(r.counted()?),
            CLOSE => match open.pop() {
                Some(root) if open.is_empty() => return Ok((File { version, root }, r.at)),
                Some(e) => Node::Element(e),
                None => return Err(format!("an end with no beginning at {}", r.at)),
            },
            _ => {
                let (name, kind) = r.name(tag)?;
                if kind == 0 {
                    if open.len() == DEPTH {
                        return Err(format!("more than {DEPTH} elements in each other at {}", r.at));
                    }
                    let e = r.open(name)?;
                    open.push(e);
                    continue;
                }
                if kind == LETTERS {
                    return Err(format!("letters as a child at {}", r.at));
                }
                Node::Value(r.value((name, kind))?)
            }
        };
        let parent = open.last_mut().ok_or_else(|| format!("a record outside the root at {}", r.at))?;
        parent.children.push(node);
    }
}

#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    names: std::collections::HashMap<String, u16>,
}

impl Writer {
    fn number(&mut self, v: u16) {
        self.out.extend(v.to_le_bytes());
    }

    fn counted(&mut self, tag: u16, bytes: &[u8]) {
        self.number(tag);
        self.out.extend((bytes.len() as i32).to_le_bytes());
        self.out.extend(bytes);
    }

    fn name(&mut self, name: &str, kind: u8) -> Result<(), String> {
        let next = self.names.len();
        let known = self.names.get(name).copied();
        let index = known.unwrap_or(next as u16);
        self.number(index | u16::from(kind) << 12);
        if known.is_none() {
            if next >= NAMES {
                return Err(format!("more than {NAMES} names"));
            }
            self.names.insert(name.into(), index);
            self.number(name.len() as u16);
            self.out.extend(name.as_bytes());
        }
        Ok(())
    }

    fn value(&mut self, v: &Value) -> Result<(), String> {
        self.name(&v.name, v.kind)?;
        if v.kind == LETTERS {
            self.number(v.bytes.len() as u16);
        }
        self.out.extend(&v.bytes);
        Ok(())
    }

    fn element(&mut self, e: &Element) -> Result<(), String> {
        self.name(&e.name, 0)?;
        self.number(e.unused[0]);
        self.number(e.unused[1]);
        self.number(e.attributes.len() as u16);
        for a in &e.attributes {
            self.value(a)?;
        }
        for n in &e.children {
            match n {
                Node::Element(e) => self.element(e)?,
                Node::Value(v) => self.value(v)?,
                Node::Text(t) => self.counted(TEXT, t),
                Node::Skipped(s) => self.counted(SKIP, s),
            }
        }
        self.number(CLOSE);
        Ok(())
    }
}

pub fn write(file: &File) -> Result<Vec<u8>, String> {
    let mut w = Writer::default();
    w.out.extend(MAGIC);
    if let Some(v) = file.version {
        w.number(VERSION);
        w.number(v);
    }
    w.element(&file.root)?;
    Ok(w.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file made up by hand, each kind of record in it once or more.
    fn made_up(version: u16) -> Vec<u8> {
        let wide = version == 1;
        let mut d = b"RBF0".to_vec();
        let mut put = |b: &[u8]| d.extend(b);
        put(&[0xFB, 0xFF, version as u8, 0]);
        // Name 0, an element with four attributes.
        put(&[0, 0, 4, 0]);
        put(b"root");
        put(&[0, 0, 0, 0, 4, 0]);
        put(&[1, 0x60, 3, 0]);
        put(b"key");
        put(&[2, 0, b'o', b'k']);
        put(&[2, 0x20, 2, 0]);
        put(b"on");
        put(&[2, 0x30]);
        put(&[3, 0x10, 1, 0]);
        put(b"n");
        put(if wide { &[9, 0, 0, 0, 0, 0, 0, 0] } else { &[9, 0, 0, 0] });
        // Children that are values: whole, broken, three numbers, yes.
        put(&[3, 0x10]);
        put(if wide { &[7, 0, 0, 0, 0, 0, 0, 0] } else { &[7, 0, 0, 0] });
        put(&[4, 0x40, 1, 0, b'f']);
        put(if wide { &[0, 0, 0, 0, 0, 0, 0xF0, 0x3F] } else { &[0, 0, 0x80, 0x3F] });
        put(&[5, 0x50, 1, 0, b'v']);
        put(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        put(&[2, 0x20]);
        // An element of the root's own name, with text, and an empty one with numbers the title does not use.
        put(&[0, 0, 0, 0, 0, 0, 0, 0]);
        put(&[0xFD, 0xFF, 3, 0, 0, 0, b'h', b'i', 0]);
        put(&[0xFF, 0xFF]);
        put(&[6, 0, 1, 0, b'e', 5, 0, 6, 0, 0, 0]);
        put(&[0xFF, 0xFF]);
        put(&[0xFC, 0xFF, 2, 0, 0, 0, 1, 2]);
        put(&[0xFF, 0xFF]);
        d
    }

    #[test]
    fn a_file_read_and_written_is_the_same_bytes() {
        for version in [0, 1] {
            let data = made_up(version);
            let (file, used) = read(&data).unwrap();
            assert_eq!(used, data.len());
            assert_eq!(write(&file).unwrap(), data);
            let root = &file.root;
            assert_eq!((root.name.as_str(), root.attribute("key"), root.children.len()), ("root", Some("ok"), 7));
            assert_eq!(root.elements().next().unwrap().text(), Some("hi"));
            assert_eq!(root.elements().nth(1).unwrap().unused, [5, 6]);
        }
    }

    #[test]
    fn what_follows_the_root_is_not_looked_at() {
        let data = made_up(1);
        let longer: Vec<u8> = data.iter().copied().chain([0xAA; 24]).collect();
        let (file, used) = read(&longer).unwrap();
        assert_eq!((used, write(&file).unwrap()), (data.len(), data));
    }

    #[test]
    fn a_file_cut_short_or_changed_is_an_error() {
        let data = made_up(1);
        for n in 0..data.len() {
            assert!(read(&data[..n]).is_err(), "cut at {n}");
        }
        // A name past those known, the long form of a record, a second version.
        for (at, tag) in [(data.len() - 2, 0x0044_u16), (data.len() - 2, 0xFFFE), (data.len() - 2, VERSION)] {
            let mut d = data.clone();
            d[at..at + 2].copy_from_slice(&tag.to_le_bytes());
            d.extend([0; 16]);
            assert!(read(&d).is_err(), "{tag:#x}");
        }
        let deep: Vec<u8> = [&b"RBF0\0\0\x01\0a"[..], &[0; 8 * DEPTH + 8]].concat();
        assert!(read(&deep).unwrap_err().contains("in each other"));
    }

    #[test]
    fn a_new_name_gets_the_next_number() {
        let (mut file, _) = read(&made_up(1)).unwrap();
        let mut e = Element::new("new");
        e.set_text("words");
        e.attributes.push(letters("key", "v"));
        file.root.children.insert(1, Node::Element(e.clone()));
        let (again, _) = read(&write(&file).unwrap()).unwrap();
        assert_eq!(again, file);
        assert_eq!(again.root.elements().next(), Some(&e));
    }
}
