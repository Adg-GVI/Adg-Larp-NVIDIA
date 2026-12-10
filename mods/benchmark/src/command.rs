//! Calls of the game's script commands. Each is a handler `void(Context*)`: 8-byte argument slots, a
//! buffer for the result, and the two counts. A handler takes the game's script lock itself.
//!
//! An integer, float or bool takes the low bytes of a slot, a vector or an entity's handle two slots.
//!
//! Ported from Z-ROX's `zrox-rt` `command.rs` (GPL-3.0-or-later, by KLVS and the Z-ROX contributors):
//! whoever reuses this credits "KLVS and Z-ROX".

use crate::game::at;
use crate::math::Vec3;

const MAX_ARGS: usize = 32;
const MAX_RESULT: usize = 8;

/// The game's handle of an entity (all zero: none).
pub type Handle = [u64; 2];

/// One call's arguments.
#[repr(C, align(16))]
#[derive(Clone)]
pub struct Args {
    slots: [u64; MAX_ARGS],
    len: usize,
}

impl Args {
    pub const fn new() -> Self {
        Self { slots: [0; MAX_ARGS], len: 0 }
    }

    pub fn u64(mut self, v: u64) -> Self {
        assert!(self.len < MAX_ARGS, "too many arguments of a command");
        self.slots[self.len] = v;
        self.len += 1;
        self
    }

    pub fn i32(self, v: i32) -> Self {
        self.u64(u64::from(v as u32))
    }

    pub fn u32(self, v: u32) -> Self {
        self.u64(u64::from(v))
    }

    pub fn f32(self, v: f32) -> Self {
        self.u32(v.to_bits())
    }

    pub fn bool(self, v: bool) -> Self {
        self.u64(u64::from(v))
    }

    /// A buffer the command writes, which must outlive the call.
    pub fn out<T>(self, p: &mut T) -> Self {
        self.u64(std::ptr::from_mut(p) as usize as u64)
    }

    pub fn vec3(self, v: Vec3) -> Self {
        self.u64(u64::from(v.x.to_bits()) | u64::from(v.y.to_bits()) << 32).u64(u64::from(v.z.to_bits()))
    }

    pub fn handle(self, h: Handle) -> Self {
        self.u64(h[0]).u64(h[1])
    }
}

/// One call's result.
#[repr(C, align(16))]
pub struct Answer([u64; MAX_RESULT]);

impl Answer {
    pub fn u32(&self) -> u32 {
        self.0[0] as u32
    }

    pub fn i32(&self) -> i32 {
        self.u32() as i32
    }

    pub fn f32(&self) -> f32 {
        f32::from_bits(self.u32())
    }

    pub fn bool(&self) -> bool {
        self.u32() != 0
    }

    pub fn vec3(&self) -> Vec3 {
        Vec3::new(self.f32(), f32::from_bits((self.0[0] >> 32) as u32), f32::from_bits(self.0[1] as u32))
    }
}

#[repr(C)]
struct Context {
    args: *mut u64,
    result: *mut u64,
    arg_count: u32,
    result_count: u32,
}

/// Calls the command whose handler is at `rva` (`addresses::command`); `result_slots`: how many
/// slots it answers with.
///
/// # Safety
/// `rva` is a command's handler in the known build, `args` what it takes, and the call is made on a
/// thread of the game's, inside the benchmark's step.
pub unsafe fn call(rva: u32, args: Args, result_slots: u32) -> Answer {
    let mut args = args;
    let mut answer = Answer([0; MAX_RESULT]);
    let mut context = Context {
        args: args.slots.as_mut_ptr(),
        result: answer.0.as_mut_ptr(),
        arg_count: args.len as u32,
        result_count: result_slots.min(MAX_RESULT as u32),
    };
    // SAFETY: by contract.
    unsafe {
        let handler: extern "system" fn(*mut Context) = std::mem::transmute(at(rva));
        handler(&mut context);
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_lie_in_slots_as_the_game_reads_them() {
        let a = Args::new().i32(-1).f32(1.5).bool(true).vec3(Vec3::new(1.0, 2.0, 3.0)).handle([7, 8]);
        let want = [
            0xFFFF_FFFF,
            u64::from(1.5f32.to_bits()),
            1,
            u64::from(1.0f32.to_bits()) | u64::from(2.0f32.to_bits()) << 32,
            u64::from(3.0f32.to_bits()),
            7,
            8,
        ];
        assert_eq!(&a.slots[..a.len], &want);
        assert_eq!(std::mem::size_of::<Context>(), 24);
    }

    #[test]
    fn an_answer_reads_back_as_what_it_is() {
        let v = Vec3::new(-4.0, 0.5, 9.0);
        let slots = Args::new().vec3(v).slots;
        let mut a = Answer([0; MAX_RESULT]);
        a.0[..2].copy_from_slice(&slots[..2]);
        assert_eq!(a.vec3(), v);
        assert_eq!(a.f32(), -4.0);
        assert!(a.bool());
    }
}
