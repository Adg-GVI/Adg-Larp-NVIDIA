//! C3RAW (docs/topics/ray-reconstruction.md "Raw reflections"): the title's five reflection
//! ray programs as DLSS Ray Reconstruction wants their rays, by [`super::super::translate_rr_raw`]:
//! a second translation of each beside its own, with the same bindings. A child module of the
//! lowering, which asks it at the instructions named here:
//!
//! - [`CULL`] traces some of the pixels of a 2x2 quad and lets the title's filters fill in the
//!   rest: here every pixel's ray is traced.
//! - [`OPAQUE`], [`WATER`] and [`WATER_SSR`] draw each ray's two random numbers from a blue-noise
//!   table of 8-bit values that repeats every 8 frames: here they are 24 bits of a hash (PCG3D) of
//!   the pixel, the frame and the attempt, and the opaque pass's noise tile moves each 8 frames.
//! - [`MATERIAL`] fades the reflections out over a surface's roughness: a pixel gets no ray when the
//!   fade (0 to 1) is above a dither that repeats every 8 frames, which the title's filters even
//!   out and Ray Reconstruction takes for detail. Here only a pixel that has faded out wholly gets
//!   none, and the fade goes out with the pixel's class number, in the byte above it: `larp-gpu`'s
//!   `rrraw` takes it from there, writes the number back and dims the reflection by it.
//!
//! Every edit is at a named instruction of a program known by its hash; [`Edits::verify`] refuses
//! the translation when one of them was not met.
//!
//! Ported from larp-more-better's `rr_raw.rs` (Beer's raw reflections; GPL-3.0-or-later). Left out:
//! its masks for tracing fewer rays than one a pixel, which it does not ship with either. Not as
//! there: its [`MATERIAL`] says nothing of the fade, so surfaces the title half fades out reflect
//! in full.

use super::*;

pub(in crate::emit) const OPAQUE: u64 = 0xfd83_93c7_f4e0_e3da;
pub(in crate::emit) const WATER: u64 = 0x0494_59e0_c78e_0d50;
pub(in crate::emit) const WATER_SSR: u64 = 0x1127_6d0c_8bbe_180a;
pub(in crate::emit) const CULL: u64 = 0x03e3_e267_83a5_799b;
pub(in crate::emit) const MATERIAL: u64 = 0xf0c9_1b4d_2578_f5bf;
/// The programs [`super::super::translate_rr_raw`] changes, by the first 8 bytes of their hash.
pub const PROGRAMS: [u64; 5] = [OPAQUE, WATER, WATER_SSR, CULL, MATERIAL];

/// Where [`CULL`] drops the pixels of a quad that get no ray.
const CULL_TEST: usize = 0xa4c;
/// Where [`OPAQUE`] makes the index into its noise tile (7 bits of x, 7 of y).
const TILE: usize = 0x1930;
/// [`MATERIAL`]'s compares of the reflections' fade with the dither, and the vector register each
/// has the fade in. The select after it makes v55 of the answer: -1 for no ray, else 0.
const FADES: [(usize, u8); 8] =
    [(0x334c, 11), (0x3408, 11), (0x34b8, 4), (0x3730, 11), (0x37dc, 4), (0x3a68, 11), (0x3b14, 4), (0x3bc4, 4)];
/// Where [`MATERIAL`] asks for v55 at its end. (Both that read it only compare it with -1.)
const FADED: usize = 0x3f2c;
/// Where [`MATERIAL`] converts the pixel's class number (v4) and stores it, in 16 bits as `n / 65535`; its
/// last store, at the same pixel.
const NUMBER: usize = 0x5d0;
const NUMBER_STORE: usize = 0x5e8;
const LAST_STORE: usize = 0x3fe8;
/// The fade a pixel has faded out from: what rounds to 255 in a byte.
const WHOLE: f32 = 254.5 / 255.0;

/// Where a ray program reads what its random numbers are made of.
struct Rays {
    /// An instruction that reads the frame's number, and the scalar register it is in.
    frame: (usize, u8),
    /// A one-dword load of the frame's constants: the render's own number is 0x308 bytes in.
    constants: usize,
    /// The load of the noise table's word.
    table: usize,
    /// The conversions of the word's first and second byte.
    bytes: [usize; 2],
}

fn rays(hash: u64) -> Option<Rays> {
    Some(match hash {
        OPAQUE => Rays { frame: (0x19dc, 56), constants: 0x1960, table: 0x1aac, bytes: [0x1abc, 0x1ab8] },
        WATER => Rays { frame: (0x654, 4), constants: 0x5c8, table: 0x6dc, bytes: [0x6e8, 0x6ec] },
        WATER_SSR => Rays { frame: (0x7b0, 26), constants: 0x74c, table: 0x80c, bytes: [0x818, 0x81c] },
        _ => return None,
    })
}

thread_local! {
    static RAW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    #[cfg(feature = "rr-terms")]
    static TERMS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(feature = "rr-terms")]
pub(in crate::emit) fn with_terms<R>(f: impl FnOnce() -> R) -> R {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) { TERMS.set(self.0); }
    }
    let _back = Back(TERMS.replace(true));
    f()
}

/// Runs `f` with [`PROGRAMS`] lowered with their edits. (Taken back on a panic too: the pipeline
/// makers catch one and go on with the thread.)
pub(in crate::emit) fn with_raw<R>(f: impl FnOnce() -> R) -> R {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            RAW.set(self.0);
        }
    }
    let _back = Back(RAW.replace(true));
    f()
}

/// The edits of the program being lowered: which program, and the bits of those met.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Edits {
    hash: u64,
    met: u32,
}

impl Edits {
    pub(super) fn current() -> Edits {
        let hash = crate::emit::by_hash::current_hash();
        if RAW.get() && PROGRAMS.contains(&hash) { Edits { hash, met: 0 } } else { Edits::default() }
    }

    fn at(&self, hash: u64) -> bool {
        self.hash == hash
    }

    pub(super) fn verify(&self) -> Result<(), Stop> {
        let all = match self.hash {
            MATERIAL => 0x1_ffff,
            OPAQUE => 0b111,
            WATER | WATER_SSR => 0b11,
            CULL => 0b1,
            _ => 0,
        };
        if self.met == all { Ok(()) } else { Err(unsupported(0, "a raw reflection edit whose instruction is not there")) }
    }
}

impl Lower<'_> {
    /// The value register `reg` has for the instruction at `at`.
    pub(super) fn raw_read(&mut self, at: usize, reg: Reg) -> Result<V, Why> {
        let value = self
            .x
            .p
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .find(|i| i.machine.offset == at)
            .and_then(|i| i.read(reg))
            .ok_or("a raw reflection operand")?;
        self.i32_of(value)
    }

    /// The dword `byte` bytes into the constants the load at `at` reads from.
    pub(super) fn raw_constant(&mut self, at: usize, byte: i32) -> Result<V, Why> {
        let (b, i, mut load) = self
            .x
            .p
            .blocks
            .iter()
            .enumerate()
            .find_map(|(b, block)| {
                let i = block.insts.iter().position(|i| i.machine.offset == at)?;
                Some((b, i, block.insts[i].clone()))
            })
            .ok_or("a raw reflection constant load")?;
        let Fields::Smem { offset, .. } = &mut load.fields else {
            return Err("a raw reflection scalar load");
        };
        *offset = byte;
        let before = self.capture.replace(Vec::new());
        let result = self.smem(&load, (b, i));
        let taken = std::mem::replace(&mut self.capture, before).unwrap_or_default();
        result?;
        match taken[..] {
            [word, ..] => Ok(word),
            _ => Err("a raw reflection constant of no dword"),
        }
    }

    /// An integer instruction's result: [`TILE`]'s index moved by the count of 8 frames.
    pub(super) fn raw_integer(&mut self, inst: &Inst, r: V) -> Result<V, Why> {
        if !self.raw.at(OPAQUE) || inst.machine.offset != TILE || inst.name() != "v_and_or_b32" {
            return Ok(r);
        }
        let frame = self.raw_read(0x19dc, Reg::S(56))?;
        self.raw.met |= 0b100;
        let c = self.cur;
        let m = &mut self.s.m;
        let (three, seven, mask) = (m.i32(3), m.i32(7), m.i32(127));
        let phase = m.bin(c, Bin::LShr, frame, three);
        let phase = m.bin(c, Bin::And, phase, seven);
        let [sx, sy] = [37, 89].map(|step| m.i32(step));
        let ox = m.bin(c, Bin::Mul, phase, sx);
        let oy = m.bin(c, Bin::Mul, phase, sy);
        let x = m.bin(c, Bin::Add, r, ox);
        let x = m.bin(c, Bin::And, x, mask);
        let y = m.bin(c, Bin::LShr, r, seven);
        let y = m.bin(c, Bin::Add, y, oy);
        let y = m.bin(c, Bin::And, y, mask);
        let y = m.bin(c, Bin::Shl, y, seven);
        Ok(m.bin(c, Bin::Or, y, x))
    }

    /// Two numbers that tell a water ray from every other of the frame: the noise word with its
    /// index, and the thread.
    fn raw_water_ray(&mut self, inst: &Inst, table: usize) -> Result<(V, V), Why> {
        let load = self
            .x
            .p
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .find(|i| i.machine.offset == table && i.name() == "buffer_load_format_x")
            .ok_or("a water ray's noise table")?;
        let vector = |i: &Inst| i.reads.iter().find(|r| matches!(r.0, Reg::V(_))).copied();
        let word = vector(inst).filter(|r| load.writes.contains(r)).ok_or("a water ray's noise word")?.1;
        let index = vector(load).ok_or("a water ray's noise index")?.1;
        let (word, index) = (self.i32_of(word)?, self.i32_of(index)?);
        let Val::I32(group) = self.compute_id("groupId.i32", 94, 0) else {
            return Err("a water ray's group");
        };
        let thread = self.s.op(self.s.entry, "flattenedThreadIdInGroup.i32", Attr::ReadNone, self.s.t.i32, 96, &[]);
        let c = self.cur;
        let m = &mut self.s.m;
        let (golden, eight) = (m.i32(0x9e37_79b9), m.i32(8));
        let x = m.bin(c, Bin::Mul, word, golden);
        let x = m.bin(c, Bin::Add, x, index);
        let y = m.bin(c, Bin::Shl, group, eight);
        let y = m.bin(c, Bin::Add, y, thread);
        Ok((x, y))
    }

    /// A byte of the noise word as a float (0 to 255): in place of it 24 bits of PCG3D over the
    /// ray, scaled so that the program's own `(byte + 0.5) / 256` gives the number itself.
    pub(super) fn raw_byte(&mut self, inst: &Inst, r: V) -> Result<V, Why> {
        let Some(pass) = rays(self.raw.hash) else { return Ok(r) };
        let Some(channel) = pass.bytes.iter().position(|&at| at == inst.machine.offset) else { return Ok(r) };
        if inst.name() != ["v_cvt_f32_ubyte0", "v_cvt_f32_ubyte1"][channel] {
            return Err("a raw reflection's byte");
        }
        let (x, y) = if self.raw.at(OPAQUE) {
            // the pixel, and the attempt of the loop around the draw
            let x = self.raw_read(0x328, Reg::V(10))?;
            let y = self.raw_read(0x328, Reg::V(11))?;
            let attempt = self.raw_read(0x1a90, Reg::S(15))?;
            let c = self.cur;
            let sixteen = self.s.m.i32(16);
            let attempt = self.s.m.bin(c, Bin::Shl, attempt, sixteen);
            (self.s.m.bin(c, Bin::Xor, x, attempt), y)
        } else {
            self.raw_water_ray(inst, pass.table)?
        };
        let frame = self.raw_read(pass.frame.0, Reg::S(pass.frame.1))?;
        let render = self.raw_constant(pass.constants, 0x308)?;
        let c = self.cur;
        self.raw.met |= 1 << channel;
        let sixteen = self.s.m.i32(16);
        let frame = self.s.m.bin(c, Bin::Shl, frame, sixteen);
        let z = self.s.m.bin(c, Bin::Xor, render, frame);
        let bits = self.raw_hash([x, y, z])[channel];
        let u = self.raw_unit(bits, 256.0);
        let half = self.s.m.f32((-0.5f32).to_bits());
        Ok(self.s.m.bin(c, Bin::Add, u, half))
    }

    /// The three numbers PCG3D makes of `v`.
    fn raw_hash(&mut self, v: [V; 3]) -> [V; 3] {
        let c = self.cur;
        let m = &mut self.s.m;
        let sixteen = m.i32(16);
        let (mul, add) = (m.i32(1_664_525), m.i32(1_013_904_223));
        let mut v = v.map(|a| {
            let a = m.bin(c, Bin::Mul, a, mul);
            m.bin(c, Bin::Add, a, add)
        });
        for round in 0..2 {
            for (i, j, k) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
                let p = m.bin(c, Bin::Mul, v[j], v[k]);
                v[i] = m.bin(c, Bin::Add, v[i], p);
            }
            if round == 0 {
                v = v.map(|a| {
                    let s = m.bin(c, Bin::LShr, a, sixteen);
                    m.bin(c, Bin::Xor, a, s)
                });
            }
        }
        v
    }

    /// The upper 24 of `bits` as a float, 0 to below `range`.
    fn raw_unit(&mut self, bits: V, range: f32) -> V {
        let c = self.cur;
        let f32t = self.s.t.f32;
        let m = &mut self.s.m;
        let eight = m.i32(8);
        let bits = m.bin(c, Bin::LShr, bits, eight);
        let u = m.cast(c, Cast::UiToFp, bits, f32t);
        let scale = m.f32((range / 16_777_216.0).to_bits());
        m.bin(c, Bin::Mul, u, scale)
    }

    /// A compare's result: every pixel past [`CULL_TEST`], and at [`FADES`] those faded out wholly.
    pub(super) fn raw_compare(&mut self, inst: &Inst, r: V) -> Result<V, Why> {
        let at = inst.machine.offset;
        if self.raw.at(CULL) && at == CULL_TEST && inst.name() == "v_cmpx_ne_u32" {
            // Its three layers each say how many of the quad's pixels are traced; a layer past
            // them is none of these passes'.
            let layer = self.raw_read(0x38, Reg::S(6))?;
            let c = self.cur;
            self.raw.met |= 1;
            let three = self.s.m.i32(3);
            let ours = self.s.m.cmp(c, pred::IULT, layer, three);
            let yes = self.s.m.bool(true);
            return Ok(self.s.m.select(c, ours, yes, r));
        }
        if self.raw.at(MATERIAL)
            && inst.name() == "v_cmp_gt_f32"
            && let Some(site) = FADES.iter().position(|f| f.0 == at)
        {
            let fade = self.fsrc(inst, 0)?;
            self.raw.met |= 1 << site;
            let whole = self.s.m.f32(WHOLE.to_bits());
            return Ok(self.s.m.cmp(self.cur, pred::OGE, fade, whole));
        }
        Ok(r)
    }

    /// A select's result: after [`FADES`]' compares, the fade in place of a 0.
    pub(super) fn raw_select(&mut self, inst: &Inst, dropped: V, r: V) -> Result<V, Why> {
        if !self.raw.at(MATERIAL) {
            return Ok(r);
        }
        let Some(site) = FADES.iter().position(|f| f.0 + 4 == inst.machine.offset) else { return Ok(r) };
        let (compare, register) = FADES[site];
        let fade = self.raw_read(compare, Reg::V(register))?;
        // C3HUNT: the title tests the maximum for eligibility in every mode.
        // Its eight v_max_f32 immediately before the compares read (v11,v12)
        // or (v4,v6). Only the stored attenuation changes. Carry a changed
        // marker in bit 31 of v55, whose only other uses test for -1.
        #[cfg(feature = "rr-terms")]
        let fade = if TERMS.get() {
            let at = compare - 4;
            if !self.x.p.blocks.iter().flat_map(|b| &b.insts).any(|i| i.machine.offset == at && i.name() == "v_max_f32") {
                return Err("a raw reflection fade maximum");
            }
            let rough = self.raw_read(at, Reg::V(register))?;
            let angular = self.raw_read(at, Reg::V(if register == 11 { 12 } else { 6 }))?;
            let mode = self.host_word(RootType::Other(crate::emit::USER_RR_FADE), 0, 0);
            let (m, c) = (&mut self.s.m, self.cur);
            let (one, two, sign, zero) = (m.i32(1), m.i32(2), m.i32(1 << 31), m.i32(0));
            let a = m.cmp(c, pred::EQ, mode, one);
            let b = m.cmp(c, pred::EQ, mode, two);
            let f = m.select(c, a, rough, fade);
            let f = m.select(c, b, angular, f);
            let differs = m.cmp(c, pred::NE, f, fade);
            let mark = m.select(c, differs, sign, zero);
            m.bin(c, Bin::Or, f, mark)
        } else { fade };
        self.raw.met |= 1 << (FADES.len() + site);
        Ok(self.s.m.select(self.cur, dropped, r, fade))
    }

    /// With [`MATERIAL`]'s last store, at its pixel (`coords`): the class number stored again, the
    /// fade in the byte above it (0 where there is no ray).
    pub(super) fn raw_store(&mut self, inst: &Inst, coords: &[V], props: (u32, u32)) -> Result<(), Why> {
        if !self.raw.at(MATERIAL) || inst.machine.offset != LAST_STORE {
            return Ok(());
        }
        let site = self
            .x
            .p
            .blocks
            .iter()
            .enumerate()
            .find_map(|(b, block)| Some((b, block.insts.iter().position(|i| i.machine.offset == NUMBER_STORE)?)))
            .ok_or("a raw reflection's class number")?;
        let to = self.descriptors.get(&(site, false)).copied().ok_or("a raw reflection's class numbers")?;
        let number = self.raw_read(NUMBER, Reg::V(4))?;
        let faded = self.raw_read(FADED, Reg::V(55))?;
        let h = self.handle(site, to, false, props)?;
        let c = self.cur;
        let (f32t, i32t) = (self.s.t.f32, self.s.t.i32);
        let m = &mut self.s.m;
        let (dropped, byte, eight) = (m.i32(u32::MAX), m.i32(255), m.i32(8));
        let (zero, most, half) = (m.f32(0), m.f32(255f32.to_bits()), m.f32(0.5f32.to_bits()));
        let dropped = m.cmp(c, pred::EQ, faded, dropped);
        // Class = (G-buffer alpha & 31) + {0,30,60,90} at 0x28c..0x5d0.
        // The extra bit is removed alongside the fade before the title reads it.
        #[cfg(feature = "rr-terms")]
        let (number, faded) = if TERMS.get() {
            let (shift, high, mask, zero) = (m.i32(24), m.i32(128), m.i32(0x7fff_ffff), m.i32(0));
            let mark = m.bin(c, Bin::LShr, faded, shift);
            let mark = m.bin(c, Bin::And, mark, high);
            let mark = m.select(c, dropped, zero, mark);
            (m.bin(c, Bin::Or, number, mark), m.bin(c, Bin::And, faded, mask))
        } else { (number, faded) };
        let fade = m.cast(c, Cast::Bitcast, faded, f32t);
        let fade = m.select(c, dropped, zero, fade);
        let fade = m.bin(c, Bin::Mul, fade, most);
        let fade = m.bin(c, Bin::Add, fade, half);
        let fade = m.cast(c, Cast::FpToUi, fade, i32t);
        let fade = m.bin(c, Bin::Shl, fade, eight);
        let number = m.bin(c, Bin::And, number, byte);
        let word = m.bin(c, Bin::Or, number, fade);
        let word = m.cast(c, Cast::UiToFp, word, f32t);
        let unit = m.f32((1.0f32 / 65535.0).to_bits());
        let word = m.bin(c, Bin::Mul, word, unit);
        let mut args = vec![h];
        args.extend(coords);
        args.extend([word; 4]);
        args.push(m.i8(0xF));
        self.raw.met |= 1 << (2 * FADES.len());
        let void = self.s.t.void;
        self.s.op(c, "textureStore.f32", Attr::NoUnwind, void, 67, &args);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edits_hold_for_their_programs_inside_the_scope_only() {
        for hash in PROGRAMS {
            let _hash = crate::emit::by_hash::enter_hash(hash);
            assert_eq!(Edits::current(), Edits::default(), "{hash:016x}");
            with_raw(|| assert_eq!(Edits::current().hash, hash));
            assert!(std::panic::catch_unwind(|| with_raw(|| panic!("a translation"))).is_err());
            assert_eq!(Edits::current(), Edits::default(), "{hash:016x}");
        }
        let _hash = crate::emit::by_hash::enter_hash(1);
        with_raw(|| assert_eq!(Edits::current(), Edits::default()));
    }

    #[test]
    fn a_missing_instruction_refuses_the_translation() {
        assert!(Edits::default().verify().is_ok());
        assert!(Edits { hash: OPAQUE, met: 0b011 }.verify().is_err());
        assert!(Edits { hash: OPAQUE, met: 0b111 }.verify().is_ok());
        assert!(Edits { hash: MATERIAL, met: 0xffff }.verify().is_err());
        assert!(Edits { hash: CULL, met: 1 }.verify().is_ok());
    }

    /// The five programs themselves, out of the title's containers, which `LARP_TITLE_DXBC` names
    /// the folder of (`<hash>.dxbc`; none is in the tree): both translations, on the card.
    #[cfg(feature = "host")]
    #[test]
    #[ignore = "needs the title's containers (LARP_TITLE_DXBC)"]
    fn the_titles_programs_have_a_second_translation_with_the_same_bindings() {
        use crate::emit::validator::Validator;
        use crate::emit::{HostShader, set_host_max_wave, translate, translate_rr_raw};
        let folder = std::path::PathBuf::from(std::env::var_os("LARP_TITLE_DXBC").expect("LARP_TITLE_DXBC"));
        // (What the card runs, as `larp-gpu` says it.)
        set_host_max_wave(32);
        let host = crate::emit::host::Host::new().expect("a device");
        for hash in PROGRAMS {
            let container = std::fs::read(folder.join(format!("{hash:016x}.dxbc"))).expect("a container");
            let stock = translate(&container).expect("the title's own");
            let raw = translate_rr_raw(&container).unwrap_or_else(|e| panic!("{hash:016x}: {e}"));
            assert_ne!(stock.dxil, raw.dxil, "{hash:016x}");
            assert_eq!(translate(&container).expect("again"), stock, "{hash:016x}: the title's own is as before");
            let bindings = |s: &HostShader| HostShader { dxil: Vec::new(), constant_reads: Vec::new(), ..s.clone() };
            assert_eq!(bindings(&stock), bindings(&raw), "{hash:016x}");
            let path = Validator::default_path();
            let mut validator = Validator::load(path.as_deref()).expect("a validator");
            for (what, shader) in [("stock", &stock), ("raw", &raw)] {
                if let Err(e) = validator.validate(&mut shader.dxil.clone()) {
                    panic!("{hash:016x} {what}: {e}");
                }
                if let Err(e) = host.compute_pipeline(shader) {
                    panic!("{hash:016x} {what}: {e}");
                }
            }
            println!("{hash:016x}: {} and {} bytes", stock.dxil.len(), raw.dxil.len());
        }
    }
}
