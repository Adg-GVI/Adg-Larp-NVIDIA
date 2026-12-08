//! The icon movie's ActionScript (an AVM2 `abc` block): a class of ours
//! goes between every icon class (`Main_Button_<n>`) and their shared base
//! (`mx.core::SpriteAsset`, see [`add_set_chooser`] for why not the base
//! itself); its constructor shows one of the icon's sets and hides the
//! other, by the platform name the title reports
//! (`flash.system.Capabilities.os`): `Xbsx` (the title's own) the pad's,
//! `XBSX` the keys. It does so when an icon is made
//! and again at every frame (an `enterFrame` listener), so icons already
//! on screen follow a change too. The title's own uses of the name all
//! lower-case it first (`platform_` + `os.toLowerCase()`), so only the
//! case is free to carry this; the layer changes it in the title's image
//! (`victory_hle::modules::keyglyphs`).
//!
//! The default keys are the icon's last child; another key set's keys,
//! where they differ, a child named [`SET_CHILD`] and the set's number; the
//! pad's set every other child. Name `k` of [`PLATFORM_NAMES`]: 0 shows the
//! pad's set (every child but the keys), any other the child of key set
//! `k - 1` when the icon has one, else the last.
//!
//! The right stick's icons (a prompt that wants the stick moved or held:
//! hot-wiring's "drag left", a wheel) name their keys child
//! [`HELD_STICK_SIGN`]; while the keys are shown and such an icon is on the
//! stage with every parent visible, the chooser also reads
//! `Capabilities.serverString` ([`HELD_STICK_READ`]) each frame, and the
//! layer counts that getter's calls to make the mouse hold the stick.
//!
//! Additions only, but for the icon classes' base and the scripts making
//! them: strings, namespaces and names are added to the constant pool, the
//! class, its script and four methods with their bodies; everything else
//! is copied as it is.

use super::Error;

/// The platform names that pick a set, in set order, joined by a space
/// (the code finds the name in this text: index / 5): the pad's (the
/// title's own name), then the key sets (`XBSX` the default's, then one a
/// key set of [`super::patch_movie_sets`]). All lower-case to the same.
pub const PLATFORM_NAMES: [&str; 1 + KEY_SETS] =
    ["Xbsx", "XBSX", "XBSx", "XBsX", "XbSX", "xBSX", "XBsx"];

/// Key sets the chooser can pick from.
pub const KEY_SETS: usize = 6;

/// The name of a key set's own child: this and the set's number (from 1;
/// set 0, the default, is the icon's last child, unnamed).
pub const SET_CHILD: &str = "vk";

struct Reader<'a> {
    d: &'a [u8],
    p: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Result<u8, Error> {
        let v = *self.d.get(self.p).ok_or(Error::Malformed("abc: short"))?;
        self.p += 1;
        Ok(v)
    }

    fn u30(&mut self) -> Result<u32, Error> {
        let mut v = 0u32;
        for i in 0..5 {
            let b = self.u8()?;
            v |= u32::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                break;
            }
        }
        Ok(v)
    }

    fn skip(&mut self, n: usize) -> Result<(), Error> {
        if self.p + n > self.d.len() {
            return Err(Error::Malformed("abc: short"));
        }
        self.p += n;
        Ok(())
    }

    fn traits(&mut self) -> Result<(), Error> {
        for _ in 0..self.u30()? {
            self.u30()?;
            let kind = self.u8()?;
            match kind & 15 {
                0 | 6 => {
                    self.u30()?;
                    self.u30()?;
                    if self.u30()? != 0 {
                        self.u8()?;
                    }
                }
                1..=5 => {
                    self.u30()?;
                    self.u30()?;
                }
                _ => return Err(Error::Malformed("abc: trait")),
            }
            if kind & 0x40 != 0 {
                for _ in 0..self.u30()? {
                    self.u30()?;
                }
            }
        }
        Ok(())
    }
}

fn put_u30(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// A pool section: where its entries lie and how many slots it counts
/// (entry 0 is implicit).
struct Pool {
    entries: std::ops::Range<usize>,
    count: u32,
}

impl Pool {
    fn slots(&self) -> u32 {
        self.count.max(1)
    }
}

/// Parses a pool section whose entries `entry` reads.
fn pool(
    r: &mut Reader<'_>,
    mut entry: impl FnMut(&mut Reader<'_>) -> Result<(), Error>,
) -> Result<Pool, Error> {
    let count = r.u30()?;
    let start = r.p;
    for _ in 1..count {
        entry(r)?;
    }
    Ok(Pool {
        entries: start..r.p,
        count,
    })
}

/// The block with the set chooser: a class of its own,
/// `victory::KeyIcon` ([`CHOOSER_NS`], [`CHOOSER`]), extending the icons' shared base
/// `class_ns`::`class_name` (`mx.core::SpriteAsset`), its constructor and
/// listener the chooser; every class that extended the base extends it
/// instead.
///
/// The base cannot carry the code itself: the title loads the icon movie
/// into a child domain of the HUD movie's (a `Loader` with no context),
/// the HUD movie defines `mx.core::SpriteAsset` too, and the parent's
/// definition of a name wins, so a changed constructor of the icon
/// movie's own `SpriteAsset` never runs (run combo1). A name no other
/// movie has is the icon movie's own.
pub fn add_set_chooser(abc: &[u8], class_ns: &str, class_name: &str) -> Result<Vec<u8>, Error> {
    let mut r = Reader { d: abc, p: 4 };
    let ints = pool(&mut r, |r| r.u30().map(drop))?;
    let uints = pool(&mut r, |r| r.u30().map(drop))?;
    let doubles = pool(&mut r, |r| r.skip(8))?;
    let mut strings: Vec<&[u8]> = vec![b""];
    let strs = pool(&mut r, |r| {
        let n = r.u30()? as usize;
        let s = r.p;
        r.skip(n)?;
        strings.push(&abc[s..s + n]);
        Ok(())
    })?;
    let mut nss: Vec<(u8, u32)> = vec![(0, 0)];
    let namespaces = pool(&mut r, |r| {
        let k = r.u8()?;
        let n = r.u30()?;
        nss.push((k, n));
        Ok(())
    })?;
    let ns_sets = pool(&mut r, |r| {
        for _ in 0..r.u30()? {
            r.u30()?;
        }
        Ok(())
    })?;
    let mut qnames: Vec<Option<(u32, u32)>> = vec![None];
    let multinames = pool(&mut r, |r| {
        let k = r.u8()?;
        match k {
            0x07 | 0x0d => {
                let ns = r.u30()?;
                let n = r.u30()?;
                qnames.push(Some((ns, n)));
            }
            0x0f | 0x10 | 0x1b | 0x1c => {
                r.u30()?;
                qnames.push(None);
            }
            0x11 | 0x12 => qnames.push(None),
            0x09 | 0x0e => {
                r.u30()?;
                r.u30()?;
                qnames.push(None);
            }
            0x1d => {
                r.u30()?;
                for _ in 0..r.u30()? {
                    r.u30()?;
                }
                qnames.push(None);
            }
            _ => return Err(Error::Malformed("abc: multiname")),
        }
        Ok(())
    })?;
    let _ = (&ints, &uints, &ns_sets);
    let name_of = |mn: u32| -> Option<(&[u8], &[u8])> {
        let (ns, n) = (*qnames.get(mn as usize)?)?;
        let (_, ns_name) = *nss.get(ns as usize)?;
        Some((*strings.get(ns_name as usize)?, *strings.get(n as usize)?))
    };
    let base = (1..qnames.len() as u32)
        .find(|&m| name_of(m) == Some((class_ns.as_bytes(), class_name.as_bytes())))
        .ok_or(Error::Malformed("abc: no shared icon class"))?;
    if (1..qnames.len() as u32)
        .any(|m| name_of(m) == Some((CHOOSER_NS.as_bytes(), CHOOSER.as_bytes())))
    {
        return Err(Error::Malformed("abc: the chooser is there already"));
    }

    let method_count = r.u30()?;
    let methods_start = r.p;
    for _ in 0..method_count {
        let params = r.u30()?;
        r.u30()?;
        for _ in 0..params {
            r.u30()?;
        }
        r.u30()?;
        let flags = r.u8()?;
        if flags & 0x08 != 0 {
            for _ in 0..r.u30()? {
                r.u30()?;
                r.u8()?;
            }
        }
        if flags & 0x80 != 0 {
            for _ in 0..params {
                r.u30()?;
            }
        }
    }
    let methods_end = r.p;
    for _ in 0..r.u30()? {
        r.u30()?;
        for _ in 0..r.u30()? {
            r.u30()?;
            r.u30()?;
        }
    }
    let metadata_end = r.p;
    // Instances: name, super, and the rest as it is.
    let class_count = r.u30()?;
    struct Instance {
        name: u32,
        sup: u32,
        rest: std::ops::Range<usize>,
        iinit: u32,
    }
    let mut instances = Vec::new();
    for _ in 0..class_count {
        let name = r.u30()?;
        let sup = r.u30()?;
        let rest = r.p;
        let flags = r.u8()?;
        if flags & 0x08 != 0 {
            r.u30()?;
        }
        for _ in 0..r.u30()? {
            r.u30()?;
        }
        let iinit = r.u30()?;
        r.traits()?;
        instances.push(Instance {
            name,
            sup,
            rest: rest..r.p,
            iinit,
        });
    }
    let classes_start = r.p;
    let mut cinits = Vec::new();
    for _ in 0..class_count {
        cinits.push(r.u30()?);
        r.traits()?;
    }
    let scripts_at = r.p;
    let script_count = r.u30()?;
    let scripts_start = r.p;
    let mut script_inits = Vec::new();
    for _ in 0..script_count {
        script_inits.push(r.u30()?);
        r.traits()?;
    }
    let bodies_at = r.p;
    let body_count = r.u30()?;
    struct Body {
        range: std::ops::Range<usize>,
        method: u32,
        head: [u32; 4],
        code: std::ops::Range<usize>,
    }
    let mut bodies = Vec::new();
    for _ in 0..body_count {
        let start = r.p;
        let method = r.u30()?;
        let head = [r.u30()?, r.u30()?, r.u30()?, r.u30()?];
        let len = r.u30()? as usize;
        let code = r.p..r.p + len;
        r.skip(len)?;
        for _ in 0..r.u30()? {
            for _ in 0..5 {
                r.u30()?;
            }
        }
        r.traits()?;
        bodies.push(Body {
            range: start..r.p,
            method,
            head,
            code,
        });
    }
    if r.p != abc.len() {
        return Err(Error::Malformed("abc: trailing bytes"));
    }
    let body_of = |m: u32| bodies.iter().find(|b| b.method == m);

    // The icon classes: those extending the base.
    let icons: Vec<usize> = (0..instances.len())
        .filter(|&i| instances[i].sup == base)
        .collect();
    let &first = icons
        .first()
        .ok_or(Error::Malformed("abc: no icon class"))?;
    // A script that makes an icon class: its init has `getlex base; newclass i`.
    let makes = |code: &[u8], class: usize| -> Result<bool, Error> {
        let ins = walk(code)?;
        Ok(ins.windows(2).any(|w| {
            code[w[0].start] == 0x60
                && u30_at(code, w[0].start + 1) == Some(base)
                && code[w[1].start] == 0x58
                && u30_at(code, w[1].start + 1) == Some(class as u32)
        }))
    };
    let mut model_script = None;
    for &m in &script_inits {
        if let Some(b) = body_of(m)
            && makes(&abc[b.code.clone()], first)?
        {
            model_script = Some(b);
        }
    }
    let model_script =
        model_script.ok_or(Error::Malformed("abc: no script making an icon class"))?;
    let model_iinit =
        body_of(instances[first].iinit).ok_or(Error::Malformed("abc: no icon constructor"))?;
    let model_cinit = body_of(cinits[first]).ok_or(Error::Malformed("abc: no icon class init"))?;

    // New constants, those the pool has already taken from it.
    let names_text = PLATFORM_NAMES.join(" ");
    let mut new_strings: Vec<String> = Vec::new();
    let mut str_ix = |t: &str| -> u32 {
        if let Some(i) = strings.iter().skip(1).position(|x| *x == t.as_bytes()) {
            return i as u32 + 1;
        }
        if let Some(i) = new_strings.iter().position(|x| x == t) {
            return strs.slots() + i as u32;
        }
        new_strings.push(t.to_owned());
        strs.slots() + new_strings.len() as u32 - 1
    };
    let mut new_nss: Vec<(u8, u32)> = Vec::new();
    let mut ns_ix = |kind: u8, name: u32| -> u32 {
        if let Some(i) = nss.iter().skip(1).position(|&x| x == (kind, name)) {
            return i as u32 + 1;
        }
        if let Some(i) = new_nss.iter().position(|&x| x == (kind, name)) {
            return namespaces.slots() + i as u32;
        }
        new_nss.push((kind, name));
        namespaces.slots() + new_nss.len() as u32 - 1
    };
    let mut new_mns: Vec<(u32, u32)> = Vec::new();
    let mut mn_ix = |ns: u32, name: u32| -> u32 {
        if let Some(i) = qnames.iter().skip(1).position(|&x| x == Some((ns, name))) {
            return i as u32 + 1;
        }
        if let Some(i) = new_mns.iter().position(|&x| x == (ns, name)) {
            return multinames.slots() + i as u32;
        }
        new_mns.push((ns, name));
        multinames.slots() + new_mns.len() as u32 - 1
    };
    let public = str_ix("");
    let ns_public = ns_ix(0x16, public);
    let system = str_ix("flash.system");
    let ns_system = ns_ix(0x16, system);
    let builtin = str_ix("http://adobe.com/AS3/2006/builtin");
    let ns_as3 = ns_ix(0x08, builtin);
    let ours = str_ix(CHOOSER_NS);
    let ns_ours = ns_ix(0x16, ours);
    let mut q = |ns: u32, name: &str| {
        let n = str_ix(name);
        mn_ix(ns, n)
    };
    let mn_caps = q(ns_system, "Capabilities");
    let mn_os = q(ns_public, "os");
    let mn_index_of = q(ns_as3, "indexOf");
    let mn_num = q(ns_public, "numChildren");
    let mn_child_at = q(ns_public, "getChildAt");
    let mn_visible = q(ns_public, "visible");
    let mn_add = q(ns_public, "addEventListener");
    let mn_target = q(ns_public, "currentTarget");
    let mn_by_name = q(ns_public, "getChildByName");
    let mn_stage = q(ns_public, "stage");
    let mn_parent = q(ns_public, "parent");
    let mn_sign_read = q(ns_public, HELD_STICK_READ);
    let mn_name = q(ns_public, "name");
    // Last of the names added (the tests find it there).
    let mn_chooser = q(ns_ours, CHOOSER);
    let str_sign = str_ix(HELD_STICK_SIGN);
    let str_set_child = str_ix(SET_CHILD);
    let str_enter = str_ix("enterFrame");
    let str_names = str_ix(&names_text);
    let (m_iinit, m_cinit, m_script, m_listener) = (
        method_count,
        method_count + 1,
        method_count + 2,
        method_count + 3,
    );
    let chooser_class = class_count;

    // The held-stick sign: when keys are shown (k != 0) and this icon's
    // keys child is the named one (a right-stick icon), and the icon is on
    // the stage and it and every parent visible, read
    // `Capabilities.<HELD_STICK_READ>`, whose native getter the layer
    // counts: a prompt that wants the right stick held is on screen.
    //
    //   if (k == 0) goto end; if (!t.stage) goto end;
    //   if (!t.getChildByName(SIGN)) goto end;
    //   p = t;
    //   top: if (!p) goto sign; if (!p.visible) goto end; p = p.parent; goto top;
    //   sign: Capabilities.<read>;
    //   end:
    let held_stick_sign = |t: u32,
                           k: u32,
                           p: u32,
                           get: &dyn Fn(&mut Vec<u8>, u32),
                           set: &dyn Fn(&mut Vec<u8>, u32)|
     -> Vec<u8> {
        let mut c = Vec::new();
        // A branch with its offset to fill in later: where the offset is.
        let branch = |c: &mut Vec<u8>, op: u8| -> usize {
            c.push(op);
            c.extend_from_slice(&[0, 0, 0]);
            c.len() - 3
        };
        let land = |c: &mut Vec<u8>, at: usize, to: usize| {
            let off = to as i32 - (at as i32 + 3);
            c[at..at + 3].copy_from_slice(&off.to_le_bytes()[..3]);
        };
        let mut to_end = Vec::new();
        get(&mut c, k);
        to_end.push(branch(&mut c, 0x12)); // iffalse: the pad's set
        get(&mut c, t);
        c.push(0x66);
        put_u30(&mut c, mn_stage);
        to_end.push(branch(&mut c, 0x12)); // iffalse
        get(&mut c, t);
        c.push(0x2c);
        put_u30(&mut c, str_sign);
        c.push(0x46);
        put_u30(&mut c, mn_by_name);
        c.push(1);
        to_end.push(branch(&mut c, 0x12));
        get(&mut c, t);
        set(&mut c, p);
        let top = c.len();
        c.push(0x09); // label
        get(&mut c, p);
        let to_sign = branch(&mut c, 0x12);
        get(&mut c, p);
        c.push(0x66);
        put_u30(&mut c, mn_visible);
        to_end.push(branch(&mut c, 0x12));
        get(&mut c, p);
        c.push(0x66);
        put_u30(&mut c, mn_parent);
        set(&mut c, p);
        let back = branch(&mut c, 0x10); // jump
        land(&mut c, back, top);
        let sign = c.len();
        land(&mut c, to_sign, sign);
        c.push(0x60);
        put_u30(&mut c, mn_caps);
        c.push(0x66);
        put_u30(&mut c, mn_sign_read);
        c.push(0x29); // pop
        let end = c.len();
        for at in to_end {
            land(&mut c, at, end);
        }
        c
    };
    #[allow(clippy::too_many_arguments)]
    let choose = |target_local: u32,
                  k: u32,
                  os: u32,
                  n: u32,
                  i: u32,
                  p: u32,
                  w: u32,
                  h: u32,
                  ch: u32,
                  nm: u32|
     -> Vec<u8> {
        let mut c = Vec::new();
        let local = |c: &mut Vec<u8>, op_short: u8, op_long: u8, n: u32| {
            if n <= 3 {
                c.push(op_short + n as u8);
            } else {
                c.push(op_long);
                put_u30(c, n);
            }
        };
        let get = |c: &mut Vec<u8>, n| local(c, 0xd0, 0x62, n);
        let set = |c: &mut Vec<u8>, n| local(c, 0xd4, 0x63, n);
        // os = Capabilities.os as a String
        c.push(0x60);
        put_u30(&mut c, mn_caps);
        c.push(0x66);
        put_u30(&mut c, mn_os);
        c.push(0x85);
        set(&mut c, os);
        // k = int((NAMES.indexOf(os) + 9) / 5) - 1: 0, 1; -1 (not
        // found) gives 0, the pad's.
        c.push(0x2c);
        put_u30(&mut c, str_names);
        get(&mut c, os);
        c.push(0x46);
        put_u30(&mut c, mn_index_of);
        c.push(1);
        c.extend_from_slice(&[0x24, 9, 0xa0, 0x24, 5, 0xa3, 0x73, 0x24, 1, 0xa1, 0x73]);
        set(&mut c, k);
        // w = SET_CHILD + (k - 1): the child of key set k - 1, if the icon
        // has one (h); n = numChildren; for i in 0..n, ch = getChildAt(i),
        // nm = ch.name:
        //   ch.visible = (k == 0) & !(nm.indexOf(SET_CHILD) == 0) & !(i == n - 1)
        //              | (k != 0) & (h & (nm == w) | !h & (i == n - 1))
        // (the pad's set: every child but the keys; a key set: its own
        // child, else the default's, the last).
        c.push(0x2c);
        put_u30(&mut c, str_set_child);
        get(&mut c, k);
        c.extend_from_slice(&[0x24, 1, 0xa1, 0xa0, 0x85]);
        set(&mut c, w);
        get(&mut c, target_local);
        get(&mut c, w);
        c.push(0x46);
        put_u30(&mut c, mn_by_name);
        c.push(1);
        c.push(0x76); // convert_b
        set(&mut c, h);
        get(&mut c, target_local);
        c.push(0x66);
        put_u30(&mut c, mn_num);
        set(&mut c, n);
        c.extend_from_slice(&[0x24, 0]);
        set(&mut c, i);
        let mut body = Vec::new();
        let last = |b: &mut Vec<u8>| {
            get(b, i);
            get(b, n);
            b.extend_from_slice(&[0x24, 1, 0xa1, 0xab]);
        };
        get(&mut body, target_local);
        get(&mut body, i);
        body.push(0x46);
        put_u30(&mut body, mn_child_at);
        body.push(1);
        set(&mut body, ch);
        get(&mut body, ch);
        body.push(0x66);
        put_u30(&mut body, mn_name);
        body.push(0x85);
        set(&mut body, nm);
        get(&mut body, ch);
        // (k == 0) & !(nm.indexOf(SET_CHILD) == 0) & !last
        get(&mut body, k);
        body.extend_from_slice(&[0x24, 0, 0xab]);
        get(&mut body, nm);
        body.push(0x2c);
        put_u30(&mut body, str_set_child);
        body.push(0x46);
        put_u30(&mut body, mn_index_of);
        body.push(1);
        body.extend_from_slice(&[0x24, 0, 0xab, 0x96, 0xa8]);
        last(&mut body);
        body.extend_from_slice(&[0x96, 0xa8]);
        // (k != 0) & (h & (nm == w) | !h & last)
        get(&mut body, k);
        body.extend_from_slice(&[0x24, 0, 0xab, 0x96]);
        get(&mut body, h);
        get(&mut body, nm);
        get(&mut body, w);
        body.extend_from_slice(&[0xab, 0xa8]);
        get(&mut body, h);
        body.push(0x96);
        last(&mut body);
        body.extend_from_slice(&[0xa8, 0xa9, 0xa8, 0xa9]);
        body.push(0x61);
        put_u30(&mut body, mn_visible);
        body.push(0xc2); // inclocal_i
        put_u30(&mut body, i);
        // The loop: label; if !(i < n) leave; body; jump to the label.
        let top = c.len();
        c.push(0x09);
        get(&mut c, i);
        get(&mut c, n);
        c.push(0x0c); // ifnlt
        let leave = body.len() as i32 + 4;
        c.extend_from_slice(&leave.to_le_bytes()[..3]);
        c.extend(body);
        c.push(0x10); // jump
        let back = top as i32 - (c.len() as i32 + 3);
        c.extend_from_slice(&back.to_le_bytes()[..3]);
        c.extend(held_stick_sign(target_local, k, p, &get, &set));
        c
    };

    // The chooser's constructor: scope, super(), the listener, a choice.
    let mut ctor = vec![0xd0, 0x30, 0xd0, 0x49, 0x00];
    ctor.extend_from_slice(&[0xd0, 0x2c]);
    put_u30(&mut ctor, str_enter);
    ctor.push(0x40);
    put_u30(&mut ctor, m_listener);
    ctor.push(0x4f);
    put_u30(&mut ctor, mn_add);
    ctor.push(2);
    ctor.extend(choose(0, 1, 2, 3, 4, 5, 6, 7, 8, 9));
    ctor.push(0x47);
    // The listener (event): its current target, then the same choice.
    let mut lis = vec![0xd1, 0x66];
    put_u30(&mut lis, mn_target);
    lis.push(0xd7);
    lis.extend(choose(3, 2, 4, 5, 6, 7, 8, 9, 10, 11));
    lis.push(0x47);
    // The chooser's script: an icon class's, making the chooser instead
    // (its own name, its class); it extends the base as they did.
    let model = &abc[model_script.code.clone()];
    let first_name = instances[first].name;
    let script = rewrite(model, |op, v, prev| match op {
        // Its global (`findpropstrict`) and its name: the chooser's.
        0x5d => Some(mn_chooser),
        0x68 if v == first_name => Some(mn_chooser),
        0x58 if v == first as u32 && prev == Some((0x60, base)) => Some(chooser_class),
        _ => None,
    })?;

    // Written out: ints, uints and doubles as they were, then the pools
    // with additions.
    let mut out = abc[..4].to_vec();
    let section = |out: &mut Vec<u8>, p: &Pool, added: u32, extra: &dyn Fn(&mut Vec<u8>)| {
        put_u30(out, p.slots() + added);
        out.extend_from_slice(&abc[p.entries.clone()]);
        extra(out);
    };
    out.extend_from_slice(&abc[4..doubles.entries.end]);
    section(&mut out, &strs, new_strings.len() as u32, &|o| {
        for s in &new_strings {
            put_u30(o, s.len() as u32);
            o.extend_from_slice(s.as_bytes());
        }
    });
    section(&mut out, &namespaces, new_nss.len() as u32, &|o| {
        for &(k, n) in &new_nss {
            o.push(k);
            put_u30(o, n);
        }
    });
    {
        let mut r = Reader {
            d: abc,
            p: namespaces.entries.end,
        };
        let start = r.p;
        let c = r.u30()?;
        for _ in 1..c {
            for _ in 0..r.u30()? {
                r.u30()?;
            }
        }
        out.extend_from_slice(&abc[start..r.p]);
    }
    section(&mut out, &multinames, new_mns.len() as u32, &|o| {
        for &(ns, n) in &new_mns {
            o.push(0x07);
            put_u30(o, ns);
            put_u30(o, n);
        }
    });
    // Methods: the chooser's constructor, class init, script init (no
    // parameters), the listener (one).
    put_u30(&mut out, method_count + 4);
    out.extend_from_slice(&abc[methods_start..methods_end]);
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
    out.extend_from_slice(&abc[methods_end..metadata_end]);
    // Instances: the icon classes extend the chooser; the chooser (sealed,
    // no interfaces, no traits) extends the base.
    put_u30(&mut out, class_count + 1);
    for (i, inst) in instances.iter().enumerate() {
        put_u30(&mut out, inst.name);
        put_u30(
            &mut out,
            if icons.contains(&i) {
                mn_chooser
            } else {
                inst.sup
            },
        );
        out.extend_from_slice(&abc[inst.rest.clone()]);
    }
    put_u30(&mut out, mn_chooser);
    put_u30(&mut out, base);
    out.push(0x01);
    put_u30(&mut out, 0);
    put_u30(&mut out, m_iinit);
    put_u30(&mut out, 0);
    // Classes as they were, and the chooser's.
    out.extend_from_slice(&abc[classes_start..scripts_at]);
    put_u30(&mut out, m_cinit);
    put_u30(&mut out, 0);
    // Scripts as they were, and the chooser's (one class trait).
    put_u30(&mut out, script_count + 1);
    out.extend_from_slice(&abc[scripts_start..bodies_at]);
    put_u30(&mut out, m_script);
    put_u30(&mut out, 1);
    put_u30(&mut out, mn_chooser);
    out.push(0x04);
    put_u30(&mut out, 0);
    put_u30(&mut out, chooser_class);
    // Bodies: the icon classes' scripts make them on the chooser.
    put_u30(&mut out, body_count + 4);
    for b in &bodies {
        let code = &abc[b.code.clone()];
        let icon_script = script_inits.contains(&b.method)
            && icons.iter().any(|&i| makes(code, i).unwrap_or(false));
        if !icon_script {
            out.extend_from_slice(&abc[b.range.clone()]);
            continue;
        }
        let code = rewrite(code, |op, v, next_is_newclass| match op {
            0x60 if v == base && next_is_newclass == Some((0x58, 0)) => Some(mn_chooser),
            _ => None,
        })?;
        put_u30(&mut out, b.method);
        for h in b.head {
            put_u30(&mut out, h);
        }
        put_u30(&mut out, code.len() as u32);
        out.extend_from_slice(&code);
        out.extend_from_slice(&abc[b.code.end..b.range.end]);
    }
    let body = |out: &mut Vec<u8>, method: u32, head: [u32; 4], code: &[u8]| {
        put_u30(out, method);
        for h in head {
            put_u30(out, h);
        }
        put_u30(out, code.len() as u32);
        out.extend_from_slice(code);
        out.extend_from_slice(&[0, 0]);
    };
    let scope = model_iinit.head[2];
    body(&mut out, m_iinit, [10, 10, scope, scope + 1], &ctor);
    body(
        &mut out,
        m_cinit,
        model_cinit.head,
        &abc[model_cinit.code.clone()],
    );
    body(&mut out, m_script, model_script.head, &script);
    body(&mut out, m_listener, [10, 12, scope + 1, scope + 1], &lis);
    Ok(out)
}

/// The chooser class's package and name: no other movie of the title has
/// them.
pub const CHOOSER_NS: &str = "victory";
pub const CHOOSER: &str = "KeyIcon";

/// The name of the keys child of the right stick's icons (the movie's
/// placements, [`super::patch_movie`]): the chooser tells them by it.
pub const HELD_STICK_SIGN: &str = "victory_rs";
/// The `flash.system.Capabilities` property the chooser reads for them
/// (no movie of the title reads it: checked over the 87 in data.rpf), so
/// that the layer, counting its native getter's calls, knows a prompt that
/// wants the right stick moved or held is on screen.
pub const HELD_STICK_READ: &str = "serverString";

fn u30_at(code: &[u8], at: usize) -> Option<u32> {
    let mut r = Reader { d: code, p: at };
    r.u30().ok()
}

/// `code` with the operand of instructions with one u30 operand replaced
/// where `f(opcode, operand, neighbour)` says, the neighbour being the
/// instruction before for a `newclass` (0x58) and the one after for a
/// `getlex` (0x60), as (opcode, operand). Code with branches is refused
/// (their offsets would change).
fn rewrite(
    code: &[u8],
    f: impl Fn(u8, u32, Option<(u8, u32)>) -> Option<u32>,
) -> Result<Vec<u8>, Error> {
    let ins = walk(code)?;
    let one = |r: &std::ops::Range<usize>| -> Option<(u8, u32)> {
        let op = code[r.start];
        matches!(op, 0x5d | 0x60 | 0x58 | 0x68 | 0x66 | 0x61 | 0x80 | 0x5e)
            .then(|| u30_at(code, r.start + 1).map(|v| (op, v)))
            .flatten()
    };
    let mut out = Vec::with_capacity(code.len() + 8);
    for (k, r) in ins.iter().enumerate() {
        let op = code[r.start];
        if (0x0c..=0x1b).contains(&op) {
            return Err(Error::Malformed("abc: a script with branches"));
        }
        let neighbour = match op {
            0x58 => k.checked_sub(1).and_then(|j| one(&ins[j])),
            0x60 => ins.get(k + 1).and_then(one).map(|(o, _)| (o, 0)),
            _ => None,
        };
        match one(r).and_then(|(op, v)| f(op, v, neighbour)) {
            Some(v) => {
                out.push(op);
                put_u30(&mut out, v);
            }
            None => out.extend_from_slice(&code[r.clone()]),
        }
    }
    Ok(out)
}

/// Every method body of a block, disassembled far enough to check: each
/// instruction's opcode is known and its operands lie inside the code,
/// branches land on instructions. For the tests.
pub fn check_bodies(abc: &[u8]) -> Result<usize, Error> {
    // Re-parse just enough: skip to the bodies the slow way by parsing it
    // through `add_set_chooser`'s reader is not reusable here, so walk.
    let mut r = Reader { d: abc, p: 4 };
    let c = r.u30()?;
    for _ in 1..c {
        r.u30()?;
    }
    let c = r.u30()?;
    for _ in 1..c {
        r.u30()?;
    }
    let c = r.u30()?;
    r.skip(8 * c.saturating_sub(1) as usize)?;
    let c = r.u30()?;
    for _ in 1..c {
        let n = r.u30()? as usize;
        r.skip(n)?;
    }
    let c = r.u30()?;
    for _ in 1..c {
        r.u8()?;
        r.u30()?;
    }
    let c = r.u30()?;
    for _ in 1..c {
        for _ in 0..r.u30()? {
            r.u30()?;
        }
    }
    let c = r.u30()?;
    for _ in 1..c {
        match r.u8()? {
            0x07 | 0x0d | 0x09 | 0x0e => {
                r.u30()?;
                r.u30()?;
            }
            0x0f | 0x10 | 0x1b | 0x1c => {
                r.u30()?;
            }
            0x11 | 0x12 => {}
            0x1d => {
                r.u30()?;
                for _ in 0..r.u30()? {
                    r.u30()?;
                }
            }
            _ => return Err(Error::Malformed("abc: multiname")),
        }
    }
    let methods = r.u30()?;
    for _ in 0..methods {
        let params = r.u30()?;
        r.u30()?;
        for _ in 0..params {
            r.u30()?;
        }
        r.u30()?;
        let flags = r.u8()?;
        if flags & 0x08 != 0 {
            for _ in 0..r.u30()? {
                r.u30()?;
                r.u8()?;
            }
        }
        if flags & 0x80 != 0 {
            for _ in 0..params {
                r.u30()?;
            }
        }
    }
    for _ in 0..r.u30()? {
        r.u30()?;
        for _ in 0..r.u30()? {
            r.u30()?;
            r.u30()?;
        }
    }
    let classes = r.u30()?;
    for _ in 0..classes {
        r.u30()?;
        r.u30()?;
        if r.u8()? & 0x08 != 0 {
            r.u30()?;
        }
        for _ in 0..r.u30()? {
            r.u30()?;
        }
        r.u30()?;
        r.traits()?;
    }
    for _ in 0..classes {
        r.u30()?;
        r.traits()?;
    }
    for _ in 0..r.u30()? {
        r.u30()?;
        r.traits()?;
    }
    let bodies = r.u30()?;
    for _ in 0..bodies {
        let m = r.u30()?;
        if m >= methods {
            return Err(Error::Malformed("abc: body of no method"));
        }
        for _ in 0..4 {
            r.u30()?;
        }
        let len = r.u30()? as usize;
        let code = abc
            .get(r.p..r.p + len)
            .ok_or(Error::Malformed("abc: short code"))?;
        check_code(code)?;
        r.skip(len)?;
        for _ in 0..r.u30()? {
            for _ in 0..5 {
                r.u30()?;
            }
        }
        r.traits()?;
    }
    if r.p != abc.len() {
        return Err(Error::Malformed("abc: trailing bytes"));
    }
    Ok(bodies as usize)
}

/// Every instruction is well formed and every branch lands on one.
fn check_code(code: &[u8]) -> Result<(), Error> {
    walk(code).map(drop)
}

/// The instructions of `code` (by the operand shapes of the opcodes the
/// exporter's code and ours use), checked: operands inside the code,
/// branches landing on instructions.
fn walk(code: &[u8]) -> Result<Vec<std::ops::Range<usize>>, Error> {
    let mut r = Reader { d: code, p: 0 };
    let mut starts = std::collections::HashSet::new();
    let mut targets = Vec::new();
    let mut ranges = Vec::new();
    while r.p < code.len() {
        let at = r.p;
        starts.insert(r.p);
        let op = r.u8()?;
        match op {
            // no operands
            0x02
            | 0x03
            | 0x09
            | 0x1c
            | 0x1d
            | 0x1e
            | 0x1f
            | 0x20
            | 0x21
            | 0x23
            | 0x26..=0x2b
            | 0x30
            | 0x47
            | 0x48
            | 0x57
            | 0x64
            | 0x70..=0x78
            | 0x82
            | 0x85
            | 0x87
            | 0x90..=0x91
            | 0x93
            | 0x95..=0x97
            | 0xa0..=0xb1
            | 0xb3
            | 0xb4
            | 0xc0
            | 0xc1
            | 0xc4..=0xc7
            | 0xd0..=0xd7 => {}
            // one u30
            0x04
            | 0x05
            | 0x08
            | 0x25
            | 0x2c..=0x2f
            | 0x31
            | 0x40
            | 0x41
            | 0x42
            | 0x49
            | 0x53
            | 0x55
            | 0x56
            | 0x58..=0x5f
            | 0x60
            | 0x61
            | 0x62
            | 0x63
            | 0x65
            | 0x66
            | 0x68
            | 0x6a
            | 0x6c..=0x6f
            | 0x80
            | 0x86
            | 0x92
            | 0x94
            | 0xb2
            | 0xc2
            | 0xc3
            | 0xf0
            | 0xf1 => {
                r.u30()?;
            }
            // two u30
            0x32 | 0x43 | 0x44 | 0x45 | 0x46 | 0x4a | 0x4c | 0x4e | 0x4f => {
                r.u30()?;
                r.u30()?;
            }
            0x24 => {
                r.u8()?;
            }
            0x0c..=0x1a => {
                let b = [r.u8()?, r.u8()?, r.u8()?];
                let off =
                    i32::from_le_bytes([b[0], b[1], b[2], if b[2] & 0x80 != 0 { 0xff } else { 0 }]);
                targets.push(r.p as i64 + i64::from(off));
            }
            0x1b => {
                r.skip(3)?;
                let n = r.u30()?;
                r.skip(3 * (n as usize + 1))?;
            }
            0xef => {
                r.u8()?;
                r.u30()?;
                r.u8()?;
                r.u30()?;
            }
            _ => return Err(Error::Malformed("abc: unknown opcode")),
        }
        ranges.push(at..r.p);
    }
    for t in targets {
        if t < 0 || !(starts.contains(&(t as usize)) || t as usize == code.len()) {
            return Err(Error::Malformed(
                "abc: a branch lands inside an instruction",
            ));
        }
    }
    Ok(ranges)
}

/// A block made here: the one class (`mx.core::SpriteAsset` extending
/// `flash.display::Sprite`) with the exporter's plain constructor. For the
/// tests.
#[cfg(test)]
pub(super) fn minimal() -> Vec<u8> {
    let mut b = vec![0x10, 0, 0x2e, 0];
    b.extend_from_slice(&[0, 0, 0]); // ints, uints, doubles
    let strings = [
        "mx.core",
        "SpriteAsset",
        "flash.display",
        "Sprite",
        "platform_test.icons",
        "Main_Button_1",
    ];
    b.push(strings.len() as u8 + 1);
    for s in strings {
        b.push(s.len() as u8);
        b.extend_from_slice(s.as_bytes());
    }
    b.extend_from_slice(&[4, 0x16, 1, 0x16, 3, 0x16, 5]); // namespaces
    b.push(0); // namespace sets
    // multinames: SpriteAsset, Sprite, Main_Button_1
    b.extend_from_slice(&[4, 0x07, 1, 2, 0x07, 2, 4, 0x07, 3, 6]);
    b.push(6);
    for _ in 0..6 {
        b.extend_from_slice(&[0, 0, 0, 0]);
    }
    b.push(0); // metadata
    // instances: SpriteAsset extends Sprite; Main_Button_1 extends it
    b.extend_from_slice(&[2, 1, 2, 0, 0, 0, 0, 3, 1, 0, 0, 3, 0]);
    b.extend_from_slice(&[1, 0, 4, 0]); // classes
    // scripts, each defining its class
    b.extend_from_slice(&[2, 2, 1, 1, 4, 0, 0, 5, 1, 3, 4, 0, 1]);
    b.push(6);
    for (m, code) in [
        (0u8, &[0xd0, 0x30, 0xd0, 0x49, 0x00, 0x47][..]),
        (1, &[0xd0, 0x30, 0x47]),
        (2, &[0xd0, 0x30, 0x5d, 1, 0x60, 2, 0x58, 0, 0x68, 1, 0x47]),
        (3, &[0xd0, 0x30, 0xd0, 0x49, 0x00, 0x47]),
        (4, &[0xd0, 0x30, 0x47]),
        (
            5,
            &[
                0xd0, 0x30, 0x5d, 3, 0x60, 1, 0x30, 0x60, 1, 0x58, 1, 0x1d, 0x68, 3, 0x47,
            ],
        ),
    ] {
        b.extend_from_slice(&[m, 2, 1, 3, 4, code.len() as u8]);
        b.extend_from_slice(code);
        b.extend_from_slice(&[0, 0]);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chooser_is_added_and_reads_back() {
        let block = minimal();
        assert_eq!(check_bodies(&block).unwrap(), 6);
        let out = add_set_chooser(&block, "mx.core", "SpriteAsset").expect("added");
        // Four more bodies (the chooser's constructor, class and script
        // inits, the listener), every body's code well formed.
        assert_eq!(check_bodies(&out).unwrap(), 10);
        assert!(out.windows(CHOOSER.len()).any(|w| w == CHOOSER.as_bytes()));
        // The icon class's script makes it on the chooser: `getlex
        // KeyIcon` (the last multiname) before its `newclass 1`.
        let names = multiname_count(&out);
        let chooser = put(names - 1);
        let mut want = vec![0x60];
        want.extend(&chooser);
        want.extend([0x58, 1]);
        assert!(out.windows(want.len()).any(|w| w == want.as_slice()));
        // and the chooser's own script makes class 2 on SpriteAsset.
        assert!(
            out.windows(3).any(|w| w == [0x60, 1, 0x58]) && out.windows(2).any(|w| w == [0x58, 2])
        );
        // The text the names are found in.
        let names = PLATFORM_NAMES.join(" ");
        assert!(out.windows(names.len()).any(|w| w == names.as_bytes()));
        // Twice: no.
        assert!(add_set_chooser(&out, "mx.core", "SpriteAsset").is_err());
        // Another class: no.
        assert!(add_set_chooser(&block, "mx.core", "Nothing").is_err());
    }

    fn put(v: u32) -> Vec<u8> {
        let mut o = Vec::new();
        put_u30(&mut o, v);
        o
    }

    /// The multiname pool's count (slots) of a block.
    fn multiname_count(abc: &[u8]) -> u32 {
        let mut r = Reader { d: abc, p: 4 };
        let _ = pool(&mut r, |r| r.u30().map(drop)).unwrap();
        let _ = pool(&mut r, |r| r.u30().map(drop)).unwrap();
        let _ = pool(&mut r, |r| r.skip(8)).unwrap();
        let _ = pool(&mut r, |r| {
            let n = r.u30()? as usize;
            r.skip(n)
        })
        .unwrap();
        let _ = pool(&mut r, |r| r.u8().and_then(|_| r.u30()).map(drop)).unwrap();
        let _ = pool(&mut r, |r| {
            for _ in 0..r.u30()? {
                r.u30()?;
            }
            Ok(())
        })
        .unwrap();
        r.u30().unwrap()
    }

    /// The choice, as the code computes it: int((indexOf + 9) / 5) - 1.
    #[test]
    fn names_pick_sets() {
        let text = PLATFORM_NAMES.join(" ");
        for (i, name) in PLATFORM_NAMES.iter().enumerate() {
            let at = text.find(name).unwrap() as f64;
            assert_eq!(((at + 9.0) / 5.0) as i32 - 1, i as i32);
        }
        // The title's own name lower-cased, or anything else: the pad's.
        assert_eq!(((-1.0f64 + 9.0) / 5.0) as i32 - 1, 0);
        assert!(text.find("xbsx").is_none());
    }
}
