//! C3HUNT: checked copies of title objects and streamed materials. Raw addresses are call-local.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

// Indirect loads for material provenance are OS-checked copies. No entity address escapes this call.
pub(crate) fn bytes<const N: usize>(address: usize) -> Option<[u8; N]> {
    use windows_sys::Win32::System::{
        Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess,
    };
    let mut out = [0; N];
    let mut n = 0;
    // SAFETY: the OS checks the source, and the destination has exactly N bytes.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const _,
            out.as_mut_ptr().cast(),
            N,
            &mut n,
        )
    };
    (ok != 0 && n == N).then_some(out)
}

pub(crate) fn pointer(at: usize) -> Option<usize> {
    bytes(at).map(usize::from_le_bytes)
}

// FUN_144e91330, FUN_14003b530: the title's slot table, inspected only through
// checked snapshots. Never call back into the streamer from the cull jobs.
pub(crate) static BASE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Materials {
    pub(crate) count: u16,
    pub(crate) dictionary: u16,
    pub(crate) first: u32,
    pub(crate) room: u16,
    pub(crate) plain: u16,
}

pub(crate) fn materials(drawable: usize) -> Option<Materials> {
    let group = pointer(drawable.checked_add(0x10)?)?;
    let list = pointer(group.checked_add(0x10)?)?;
    let count = u16::from_le_bytes(bytes(group.checked_add(0x18)?)?);
    if list == 0 || !(1..=128).contains(&count) {
        return None;
    }
    let mut found = Materials {
        count,
        dictionary: 0,
        first: 0,
        room: 0,
        plain: 0,
    };
    for i in 0..count {
        let material = pointer(list.checked_add(usize::from(i) * 8)?)?;
        // FUN_140d6a360 passes the effect's name to FUN_140d6a620. The first
        // word on disk becomes a pointer to the effect when it is loaded.
        let effect = pointer(material)?;
        let hash = u32::from_le_bytes(bytes(effect.checked_add(0xd10)?)?);
        if hash == 0 {
            return None;
        }
        if i == 0 {
            found.first = hash
        }
        // Archive names standard_2lyr_interior and standard. Check against the live
        // material before treating these file-format fields as runtime evidence.
        found.room += u16::from(hash == 0x281e9287);
        found.plain += u16::from(hash == 0xbcf03fc1);
    }
    Some(found)
}

// C3HUNT: the census retains only numeric fingerprints of the resident
// dictionary and drawable. Resolve them afresh before reading the materials.
pub(crate) struct Resident {
    pub(crate) table: usize,
    pub(crate) base: usize,
    pub(crate) slot_at: usize,
    pub(crate) item: usize,
    pub(crate) drawable: usize,
    pub(crate) dictionary: u16,
}

impl Resident {
    pub(crate) fn inspect(&self) -> Option<Materials> {
        let mut value = materials(self.drawable)?;
        value.dictionary = self.dictionary;
        if pointer(self.slot_at)? != self.item
            || pointer(self.table.checked_add(0x38)?)? != self.base
        {
            return None;
        }
        Some(value)
    }
}

#[cfg(feature = "monitors")]
pub(crate) fn loaded(ticket: u32, kind: u8, index: u8) -> Option<Materials> {
    resident(ticket, kind, index)?.inspect()
}

pub(crate) fn resident(ticket: u32, kind: u8, index: u8) -> Option<Resident> {
    if BASE.load(Relaxed) == 0 {
        return None;
    }
    let slot = (ticket & 0x3fffff) as usize;
    if slot == 0x3fffff || kind & 8 == 0 {
        return None;
    }
    let offset = match kind & 7 {
        1 => 0x0a92_e8a0,
        2 => 0x0a92_e7d0,
        3 => 0x0a92_e700,
        _ => return None,
    };
    let table = BASE.load(Relaxed).checked_add(offset)?;
    let marks = pointer(table.checked_add(0x60)?)?;
    if bytes::<1>(marks.checked_add(slot / 8)?)?[0] & (1 << (slot % 8)) == 0 {
        return None;
    }
    let stride = u32::from_le_bytes(bytes(table.checked_add(0x40)?)?) as usize;
    if !(8..=65536).contains(&stride) {
        return None;
    }
    let base = pointer(table.checked_add(0x38)?)?;
    let slot_at = base.checked_add(slot.checked_mul(stride)?)?;
    let item = pointer(slot_at)?;
    let mut dictionary = 0;
    let drawable = match kind & 7 {
        1 => pointer(item.checked_add(0x18)?)?,
        2 => item,
        3 => {
            let count = u16::from_le_bytes(bytes(item.checked_add(0x28)?)?);
            dictionary = count;
            if u16::from(index) >= count {
                return None;
            }
            let list = pointer(item.checked_add(0x30)?)?;
            pointer(list.checked_add(8 * usize::from(index))?)?
        }
        _ => return None,
    };
    Some(Resident {
        table,
        base,
        slot_at,
        item,
        drawable,
        dictionary,
    })
}

// Same sky direction as keylight::TO_SUN, not the key light (which can be the moon).
// Sample it beside the title's clock so a registration from daylight cannot masquerade
// as a night observation when the clock changes without re-streaming the building.
pub(crate) fn sky() -> Option<(u32, u32, f32)> {
    let base = BASE.load(Relaxed);
    if base == 0 {
        return None;
    }
    let hour = u32::from_le_bytes(bytes(base + crate::gametime::WORLD_HOUR)?);
    let minute = u32::from_le_bytes(bytes(base + crate::gametime::WORLD_HOUR + 4)?);
    let z = f32::from_le_bytes(bytes(base + 0x0861_7e50 + 8)?);
    (hour < 24 && minute < 60 && (-1.001..=1.001).contains(&z)).then_some((hour, minute, z))
}

pub(crate) fn word(at: usize) -> Option<u32> {
    bytes(at).map(u32::from_le_bytes)
}

// Same place, active slot and strength as roomlights::power. Never infer power from
// the mere presence of an entry. All indirect loads here are OS-checked copies.
pub(crate) fn powered(place: i32) -> Option<bool> {
    let base = BASE.load(Relaxed);
    if place < 0 || place as u32 >= word(base + 0x0752_89ac)? {
        return None;
    }
    let p = pointer(base + 0x0752_89b0)?.checked_add(place as usize * 24)?;
    let row = bytes::<24>(p)?;
    let index =
        |i: usize| u32::from_le_bytes([row[i], row[i + 1], row[i + 2], row[i + 3]]) as usize;
    let flags = row[20];
    if flags & 1 == 0 {
        return Some(false);
    }
    if flags & 10 == 8 {
        return Some(true);
    }
    let variants = pointer(pointer(base + 0x0752_89a0)?.checked_add(8 + index(0) * 32)?)?;
    let (ptr, stride) = if flags & 6 == 2 { (8, 16) } else { (24, 32) };
    let slots = pointer(variants.checked_add(index(4) * 64 + ptr)?)?;
    let strength = f32::from_bits(word(slots.checked_add(index(12) * stride + 4)?)?);
    Some(strength.is_finite() && strength > 0.0)
}
