//! C3NIGHT (docs/topics/bounced-light.md "Rooms behind windows"): how blurred a ray sees the room behind a window.
//!
//! The nine hit programs that draw those rooms take each texture at the level a ray's width asks for, as if every
//! texture had 128 texels a metre: `log2(2 * length * spread) + 7`, up to 5 levels short of the last. For a wall that
//! is right. The room is a cube map, 512 texels wide over a room of about 4 m (128 a metre), of which most rooms have
//! 128 loaded, and the stop leaves it at level 3: a ray of the bounced light, metres wide where it meets the
//! window, reads one texel, and one of a lamp lights a wall across the street for a frame. Here the room's level is
//! the same rule's, counted from the width of the cube that is loaded and without the stop. A narrow ray (a
//! reflection's) reads what it read. The light is the same in the mean: the levels keep it.

use super::*;

/// A program: where the ray's length is read and in which vector register, a load of its pass's constants (the
/// spread is 0x10 in), and the two lookups of the room.
struct Program {
    hash: u64,
    length: (usize, u8),
    constants: usize,
    rooms: [usize; 2],
}

const fn program(hash: u64, length: (usize, u8), constants: usize, rooms: [usize; 2]) -> Program {
    Program { hash, length, constants, rooms }
}

const PROGRAMS: [Program; 9] = [
    program(0x08f9_14ee_c26d_44e7, (0x1e84, 8), 0x1e14, [0x4640, 0x464c]),
    program(0x631d_7f5b_c269_2fd2, (0x2380, 10), 0x2268, [0x49a0, 0x49ac]),
    program(0x8d7b_f995_8331_0094, (0x1cec, 3), 0x1ce0, [0x3f84, 0x3f90]),
    program(0x9264_6708_c365_1a59, (0x2040, 8), 0x2034, [0x4400, 0x440c]),
    program(0x9aa6_1fc9_3f91_d095, (0x1e84, 8), 0x1e14, [0x4670, 0x467c]),
    program(0xc60a_8cc2_6834_70c3, (0x2540, 3), 0x245c, [0x4b18, 0x4b24]),
    program(0xd46d_fa0a_9022_64ca, (0x1c14, 10), 0x1c08, [0x3eb0, 0x3ebc]),
    program(0xd846_45ae_bf8d_ca8f, (0x2540, 3), 0x245c, [0x4b18, 0x4b24]),
    program(0xe824_63da_e16a_79ee, (0x2380, 10), 0x2268, [0x49a0, 0x49ac]),
];
/// Where the spread is in the pass's constants.
const SPREAD: i32 = 0x10;
/// A room's width in metres: what 512 texels at the title's 128 a metre are.
const ROOM: f32 = 4.0;

impl Lower<'_> {
    /// The level of a lookup of the cube map `texture`: at a room's no less than the ray is wide.
    pub(super) fn room_level(&mut self, inst: &Inst, texture: V, lod: V) -> Result<V, Why> {
        let hash = crate::emit::by_hash::current_hash();
        let Some(p) = PROGRAMS.iter().find(|p| p.hash == hash && p.rooms.contains(&inst.machine.offset)) else {
            return Ok(lod);
        };
        let length = self.raw_read(p.length.0, Reg::V(p.length.1))?;
        let length = self.as_float(length);
        let spread = self.raw_constant(p.constants, SPREAD)?;
        let spread = self.as_float(spread);
        let c = self.cur;
        let i32t = self.s.t.i32;
        let dims = self.s.m.named_struct("dx.types.Dimensions", vec![i32t; 4]);
        let zero = self.s.m.i32(0);
        let d = self.s.op(c, "getDimensions", Attr::ReadOnly, dims, 72, &[texture, zero]);
        let texels = self.s.m.extract(c, d, 0);
        let texels = self.s.m.cast(c, Cast::UiToFp, texels, self.s.t.f32);
        // The ray's width in texels of the room.
        let scale = self.s.m.f32((2.0 / ROOM).to_bits());
        let wide = self.s.m.bin(c, Bin::Mul, length, spread);
        let wide = self.s.m.bin(c, Bin::Mul, wide, scale);
        let wide = self.s.m.bin(c, Bin::Mul, wide, texels);
        let wide = self.unary(23, wide); // log2
        #[cfg(all(test, feature = "host"))]
        MET.set(MET.get() + 1);
        Ok(self.binary(35, lod, wide)) // maximum
    }
}

#[cfg(all(test, feature = "host"))]
thread_local! {
    /// The rooms' lookups widened.
    static MET: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(all(test, feature = "host"))]
mod tests {
    use super::*;

    /// The nine programs themselves, out of a cache's `pipelines` folder (`LARP_CENSUS_DIR`, only read): both lookups of
    /// each are met, Microsoft's validator takes them and the card makes them.
    #[test]
    #[ignore = "reads the user's programs (LARP_CENSUS_DIR)"]
    fn both_lookups_of_a_room_are_as_wide_as_the_ray() {
        use crate::emit::validator::Validator;
        crate::emit::set_host_max_wave(32);
        let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
        let file = std::fs::read(dir.join("created-shaders.bin")).expect("the containers");
        let host = crate::emit::host::Host::new().expect("a device");
        let mut validator = Validator::load(Validator::default_path().as_deref()).expect("a validator");
        let (mut at, mut found) = (8, Vec::new());
        while let Some(n) = file.get(at..at + 4) {
            let n = u32::from_le_bytes(n.try_into().unwrap()) as usize;
            let Some(container) = file.get(at + 4..at + 4 + n) else { break };
            at += 4 + n;
            let name = u64::from_be_bytes(blake3::hash(container).as_bytes()[..8].try_into().unwrap());
            if !PROGRAMS.iter().any(|p| p.hash == name) || found.contains(&name) {
                continue;
            }
            MET.set(0);
            let shader = crate::emit::translate(container).unwrap_or_else(|e| panic!("{name:016x}: {e}"));
            assert!(MET.get() >= 2 && MET.get() % 2 == 0, "{name:016x}: {} lookups", MET.get());
            validator.validate(&mut shader.dxil.clone()).unwrap_or_else(|e| panic!("{name:016x}: {e}"));
            host.compute_pipeline(&shader).unwrap_or_else(|e| panic!("{name:016x}: {e}"));
            println!("{name:016x}: {} lookups, {} bytes", MET.get(), shader.dxil.len());
            found.push(name);
        }
        assert_eq!(found.len(), PROGRAMS.len(), "{found:016x?}");
    }
}
