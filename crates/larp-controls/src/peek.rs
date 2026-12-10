//! Reads of game memory that can't fault: each is a copy through `ReadProcessMemory`
//! ([`crate::host::os::read_memory`]), so a pointer into a page that isn't there gives 0 / None instead of
//! a crash. For walking structures the game may be building or tearing down while we look (the
//! menus' focus trees, the inventory).

fn raw(at: usize, out: &mut [u8]) -> bool {
    crate::host::os::read_memory(at, out)
}

pub fn copy(at: usize, len: usize) -> Option<Vec<u8>> {
    if len == 0 || len > (64 << 20) {
        return None;
    }
    let mut b = vec![0u8; len];
    raw(at, &mut b).then_some(b)
}

fn read<const N: usize>(at: usize) -> [u8; N] {
    let mut b = [0u8; N];
    if !raw(at, &mut b) {
        b = [0; N];
    }
    b
}

pub fn r64(at: usize) -> usize {
    u64::from_le_bytes(read::<8>(at)) as usize
}
pub fn r32(at: usize) -> u32 {
    u32::from_le_bytes(read::<4>(at))
}
pub fn r16(at: usize) -> u16 {
    u16::from_le_bytes(read::<2>(at))
}
pub fn r8(at: usize) -> u8 {
    read::<1>(at)[0]
}
pub fn rf32(at: usize) -> f32 {
    f32::from_bits(r32(at))
}

/// A plausible user-space pointer (4-byte aligned).
pub fn ptr(at: usize) -> bool {
    at >= 0x1_0000 && (at as u64 >> 47) == 0 && at.is_multiple_of(4)
}

/// An object the game's own functions may be called on: readable, its vtable inside the game image.
pub fn obj(base: usize, at: usize) -> bool {
    ptr(at) && {
        let vt = r64(at);
        vt >= base && vt < base + 0x0C00_0000
    }
}
