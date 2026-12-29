//! C3THIRDS (docs/topics/ray-reconstruction.md "Whole numbers past 2^24"): the place of a pixel's record of three dwords.
//!
//! The title keeps what a reflection ray hit in a buffer of three dwords a pixel. The programs that shade the hits find
//! a pixel's record in whole numbers (`v_lshl_add_u32 v, p, 1, p`), the one that traces and some thirty others in floats:
//!
//! ```text
//! v_cvt_f32_u32 x ; v_cvt_f32_u32 y ; v_fmac_f32 p = x + width * y
//! v_mul_legacy_f32 r = 3.0 * p ; v_cvt_u32_f32 r
//! ```
//!
//! A float holds every whole number up to 2^24 only. With a ray for every pixel of 3840 x 2160 the place passes it at
//! pixel 5,592,406, in row 1456: from there every odd pixel's record lands a dword aside, in its neighbour's. The console
//! never has that many rays. Here the conversion gives the whole number the product has before it is rounded: `p` itself is
//! right far beyond that, and twice `p` is whole wherever the product is past 2^24. Below 2^24 nothing changes.

use super::*;

/// 3.0, 2^24 and 2^31 as floats.
const THREE: u32 = 0x4040_0000;
const LAST: u32 = 0x4B80_0000;
const END: u32 = 0x4F00_0000;

/// The multiply-adds a pixel's number is made by.
const SUMS: [&str; 6] = ["v_fmac_f32", "v_mac_f32", "v_mad_f32", "v_fma_f32", "v_mac_legacy_f32", "v_mad_legacy_f32"];

/// The vector instruction's sources if it changes none of them, nor its result.
fn plain(inst: &Inst) -> Option<&[Operand]> {
    match &inst.fields {
        Fields::Valu(v) if v.dpp.is_none() && v.sdwa.is_none() && v.abs == 0 && v.neg == 0 && !v.clamp && v.omod == 0 => Some(&v.src),
        _ => None,
    }
}

fn read(inst: &Inst, op: &Operand) -> Option<Value> {
    match *op {
        Operand::Vector { reg, .. } => inst.read(Reg::V(reg)),
        _ => None,
    }
}

impl<'a> Lower<'a> {
    /// The instruction that writes `value`.
    fn maker(&self, value: Value) -> Option<(usize, usize, &'a Inst)> {
        let p = self.x.p;
        p.blocks.iter().enumerate().find_map(|(b, block)| {
            let i = block.insts.iter().position(|i| i.writes.iter().any(|w| w.1 == value))?;
            Some((b, i, &block.insts[i]))
        })
    }

    /// The pixel's number of which instruction `i` of block `b` makes three times a whole number, and the product, if it is
    /// that instruction.
    fn thrice(&self, b: usize, i: usize) -> Option<(Value, Value)> {
        let inst = &self.x.p.blocks[b].insts[i];
        if inst.name() != "v_cvt_u32_f32" {
            return None;
        }
        let product = read(inst, plain(inst)?.first()?)?;
        let (at, k, times) = self.maker(product)?;
        if !matches!(times.name(), "v_mul_f32" | "v_mul_legacy_f32") {
            return None;
        }
        // The product is of this pixel in every lane that converts it: made in every lane, or in the same ones.
        let guards = &self.x.st.guards;
        if guards[at][k].is_some() && (at != b || guards[at][k] != guards[b][i]) {
            return None;
        }
        let pixel = match plain(times)? {
            [Operand::Literal(THREE), x] | [x, Operand::Literal(THREE)] => read(times, x)?,
            _ => return None,
        };
        // (A sum held between 0 and 1 is a level of four, no pixel. Where the sum's own parts come from is not asked: other
        // lanes may have written their registers since.)
        let (_, _, sum) = self.maker(pixel)?;
        (SUMS.contains(&sum.name()) && plain(sum).is_some()).then_some((pixel, product))
    }

    /// The whole number of instruction `i` of block `b`, if it is the place of a pixel's three dwords made in floats.
    pub(super) fn third(&mut self, b: usize, i: usize) -> Result<Option<V>, Why> {
        if self.free_on {
            return Ok(None);
        }
        let Some((pixel, product)) = self.thrice(b, i) else {
            return Ok(None);
        };
        let (pixel, product) = (self.float_of(pixel)?, self.float_of(product)?);
        let (c, m) = (self.cur, &mut self.s.m);
        let i32t = self.s.t.i32;
        let [last, end] = [LAST, END].map(|x| m.f32(x));
        let [one, three] = [1, 3].map(|x| m.i32(x));
        let title = m.cast(c, Cast::FpToUi, product, i32t);
        // Past 2^24 the pixel's number is over 2^22: its halves are whole when doubled.
        let twice = m.bin(c, Bin::Add, pixel, pixel);
        let twice = m.cast(c, Cast::FpToUi, twice, i32t);
        let six = m.bin(c, Bin::Mul, twice, three);
        let whole = m.bin(c, Bin::LShr, six, one);
        let past = m.cmp(c, pred::OGE, product, last);
        let held = m.cmp(c, pred::OLT, product, end);
        let past = m.bin(c, Bin::And, past, held);
        #[cfg(all(test, feature = "host"))]
        MET.set(MET.get() + 1);
        Ok(Some(m.select(c, past, whole, title)))
    }
}

#[cfg(all(test, feature = "host"))]
thread_local! {
    /// The places made whole.
    static MET: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What [`Lower::third`] emits, in Rust.
    fn ours(pixel: f32) -> u32 {
        let product = 3.0 * pixel;
        if product >= f32::from_bits(LAST) && product < f32::from_bits(END) { ((pixel + pixel) as u32).wrapping_mul(3) >> 1 } else { product as u32 }
    }

    /// Every pixel of a 4K and an 8K picture has the record its readers look in; the title's own floats miss from row 1456
    /// of 4K on, at every other pixel, and at none before.
    #[test]
    fn every_pixels_record_is_where_its_readers_look() {
        for (w, h) in [(3840u32, 2160u32), (5120, 2160), (7680, 2160)] {
            let (mut first, mut missed) = (None, 0u32);
            for y in 0..h {
                for x in 0..w {
                    let p = y * w + x;
                    let pixel = (y as f32).mul_add(w as f32, x as f32);
                    assert_eq!(ours(pixel), 3 * p, "{x} {y} of {w}");
                    if (3.0 * pixel) as u32 != 3 * p {
                        first = first.or(Some(p));
                        missed += 1;
                    }
                }
            }
            let first = first.expect("the title's floats miss");
            assert_eq!(first, (1 << 24) / 3 + 2, "{w}");
            if w == 3840 {
                assert_eq!(first / w, 1456);
                assert_eq!(missed, (w * h - first).div_ceil(2));
            }
        }
    }

    /// A number between two whole ones, and one out of a u32's reach, are what the title's conversion makes of them.
    #[test]
    fn other_numbers_are_the_titles() {
        for x in [0.0, 0.4, 7.9, 1e6 + 0.5, 5_592_405.0, 1e9, 2e9, f32::MAX, f32::NAN, -3.0] {
            assert_eq!(ours(x), (3.0 * x) as u32, "{x}");
        }
    }

    /// The title's programs that make the place in floats and run as translations, by the name in them; then those with three
    /// times a sum held between 0 and 1, which stay as they are.
    #[cfg(feature = "host")]
    const PROGRAMS: [(u64, &str, bool); 23] = [
        (0xf8f7_1293_0c60_6707, "DeferredFallback_BVH", true),
        (0x6254_3c14_e97e_7ed7, "DeferredGather_Fallback", true),
        (0x06bb_6e72_8c7c_99bf, "RayMiss", true),
        (0xedb8_e662_37fc_38e6, "RayPrePass_Alpha_SSR", true),
        (0xd2b1_69b8_2f67_ec5b, "RayPrePass_Alpha", true),
        (0x7168_dd78_1ca7_efb9, "RayPrePass_Opaque_SSR", true),
        (0xfd83_93c7_f4e0_e3da, "RayPrePass_Opaque", true),
        (0x0494_59e0_c78e_0d50, "RayPrePass_Water", true),
        (0x1127_6d0c_8bbe_180a, "RayPrePass_Water_SSR", true),
        (0xbb85_ae39_b748_72a7, "ResolveGBuffer_Alpha", true),
        (0xa647_8bc7_f371_1c07, "ResolveGBuffer_Opaque", true),
        (0x3b91_b8b7_fbd3_6f87, "ResolveGBuffer_Water", true),
        (0x4be5_9685_cba3_5bdf, "ResolveScreenSpace_GBufferSSR", true),
        (0x130d_3d04_172e_5456, "ResolveScreenSpace", true),
        (0xd1dd_30f4_25ea_54d4, "ResolveVBuffer_ce96dfbc", true),
        (0x381b_0f53_73ee_35d4, "ResolveVBuffer_ddc66de0", true),
        (0x89ed_0b98_1f99_573c, "ResolveVolumetrics", true),
        (0x010a_50ce_68d0_2c16, "InterpolateStrands, one of 80", false),
        (0x88de_f822_f75b_d744, "RayBudgeting_Cull", false),
        (0x03e3_e267_83a5_799b, "RayBudgeting_Cull_RayBinning", false),
        (0x1c26_8875_ec1a_e9b3, "RaytracingResolve_18a17e12", false),
        (0x7758_64f2_dfc8_8998, "RaytracingResolve_c5cb017e", false),
        (0x154c_ad3e_8a01_4898, "RaytracingResolve_f21e9178", false),
    ];

    /// The programs themselves, out of a cache's `pipelines` folder (`LARP_CENSUS_DIR`, only read): the place is met in
    /// each that has it, Microsoft's validator takes them and the card makes them.
    #[cfg(feature = "host")]
    #[test]
    #[ignore = "reads the user's programs (LARP_CENSUS_DIR)"]
    fn every_program_that_makes_the_place_in_floats_is_met() {
        use crate::emit::validator::Validator;
        crate::emit::set_host_max_wave(32);
        let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
        let file = std::fs::read(dir.join("created-shaders.bin")).expect("the containers");
        let host = crate::emit::host::Host::new().expect("a device");
        let mut validator = Validator::load(Validator::default_path().as_deref()).expect("a validator");
        let (mut at, mut found, mut wrong) = (8, Vec::new(), Vec::new());
        while let Some(n) = file.get(at..at + 4) {
            let n = u32::from_le_bytes(n.try_into().unwrap()) as usize;
            let Some(container) = file.get(at + 4..at + 4 + n) else { break };
            at += 4 + n;
            let hash = u64::from_be_bytes(blake3::hash(container).as_bytes()[..8].try_into().unwrap());
            let Some(&(_, name, place)) = PROGRAMS.iter().find(|p| p.0 == hash) else { continue };
            if found.contains(&hash) {
                continue;
            }
            found.push(hash);
            MET.set(0);
            let made = crate::emit::translate(container).map_err(|e| e.to_string()).and_then(|shader| {
                validator.validate(&mut shader.dxil.clone()).map_err(|e| e.to_string())?;
                host.compute_pipeline(&shader)?;
                Ok(shader.dxil.len())
            });
            println!("{hash:016x} {name}: {} places, {made:?}", MET.get());
            if made.is_err() || (MET.get() > 0) != place {
                wrong.push((name, MET.get(), made));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!(found.len(), PROGRAMS.len(), "{found:016x?}");
    }
}
