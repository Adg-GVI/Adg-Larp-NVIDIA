//! Read the physical controller before the title's disabled-control filtering.
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

#[repr(C)]
#[derive(Default)]
struct Gamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    left_x: i16,
    left_y: i16,
    right_x: i16,
    right_y: i16,
}

#[repr(C)]
#[derive(Default)]
struct State {
    packet: u32,
    pad: Gamepad,
}

type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;
static GET_STATE: AtomicUsize = AtomicUsize::new(0);
static SLOT: AtomicUsize = AtomicUsize::new(4);
static RETRY_AT: AtomicU64 = AtomicU64::new(0);

fn resolve() -> Option<GetState> {
    let mut address = GET_STATE.load(Ordering::Acquire);
    if address == 0 {
        // SAFETY: called within a Windows x64 host. Load only the system DLL,
        // retaining it for the lifetime of the cached function pointer.
        address = unsafe {
            let mut proc = zrox_rt::win32::resolve_proc("xinput1_4.dll", "XInputGetState");
            if proc.is_none() {
                type LoadLibrary = unsafe extern "system" fn(*const u16, *mut core::ffi::c_void, u32) -> *const u8;
                if let Some(load) = zrox_rt::win32::resolve_proc("kernelbase.dll", "LoadLibraryExW") {
                    let load: LoadLibrary = core::mem::transmute(load);
                    let name: alloc::vec::Vec<u16> = "xinput1_4.dll\0".encode_utf16().collect();
                    let module = load(name.as_ptr(), core::ptr::null_mut(), 0x800); // SEARCH_SYSTEM32
                    if !module.is_null() {
                        proc = zrox_rt::win32::find_export(module, "XInputGetState");
                    }
                }
            }
            proc.map_or(1, |p| p as usize)
        };
        GET_STATE.store(address, Ordering::Release);
    }
    if address <= 1 { None } else {
        // SAFETY: the cached pointer is the system XInputGetState export.
        Some(unsafe { core::mem::transmute::<usize, GetState>(address) })
    }
}

pub(super) fn menu_bits(buttons: u16) -> u8 {
    let map = [
        (0x0001, super::PAD_UP), (0x0002, super::PAD_DOWN),
        (0x0004, super::PAD_LEFT), (0x1000, super::PAD_A),
        (0x2000, super::PAD_B), (0x0100, super::PAD_LB),
        (0x0200, super::PAD_RB), (0x0008, super::PAD_RIGHT),
    ];
    map.iter().filter(|(bit, _)| buttons & bit != 0).fold(0, |all, (_, m)| all | m)
}

/// Every button of the controller held now (XInput bits); `None` with no controller connected.
/// Read once per runtime step: the menu's buttons and the actions' buttons both come from it.
pub(super) fn raw(now: u64) -> Option<u16> {
    let get = resolve()?;
    if zrox_rt::win32::focused_window().is_none() { return Some(0); }
    let slot = SLOT.load(Ordering::Relaxed);
    let mut state = State::default();
    if slot < 4 {
        // SAFETY: exact XINPUT_STATE layout and a valid controller index.
        if unsafe { get(slot as u32, &mut state) } == 0 {
            return Some(state.pad.buttons);
        }
        SLOT.store(4, Ordering::Relaxed);
    }
    if now < RETRY_AT.load(Ordering::Relaxed) { return None; }
    RETRY_AT.store(now.saturating_add(2000), Ordering::Relaxed);
    for index in 0..4 {
        // SAFETY: exact XINPUT_STATE layout and a valid controller index.
        if unsafe { get(index, &mut state) } == 0 {
            SLOT.store(index as usize, Ordering::Relaxed);
            return Some(state.pad.buttons);
        }
    }
    None
}

/// One stick axis as -1..1 (up and right +), with the controller makers' usual inner dead zone (7849 of 32767)
/// taken out so a stick at rest reads 0.
pub(super) fn stick(v: i16) -> f32 {
    const DEAD: f32 = 7849.0;
    let v = f32::from(v).max(-32767.0);
    let m = (v.abs() - DEAD).max(0.0) / (32767.0 - DEAD);
    if v < 0.0 { -m } else { m }
}

/// The left stick and the triggers of the controller found by [`raw`] (x, y, left trigger, right trigger; sticks
/// -1..1 with up +, triggers 0..1); `None` with no controller found yet or the game's window not in front.
pub(super) fn axes() -> Option<[f32; 4]> {
    let get = resolve()?;
    if zrox_rt::win32::focused_window().is_none() { return None; }
    let slot = SLOT.load(Ordering::Relaxed);
    if slot >= 4 { return None; }
    let mut state = State::default();
    // SAFETY: exact XINPUT_STATE layout and a valid controller index.
    if unsafe { get(slot as u32, &mut state) } != 0 { return None; }
    let p = &state.pad;
    Some([stick(p.left_x), stick(p.left_y), f32::from(p.left_trigger) / 255.0, f32::from(p.right_trigger) / 255.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sticks_read_zero_at_rest_and_one_at_the_ends() {
        assert_eq!(stick(0), 0.0);
        assert_eq!(stick(7000), 0.0);
        assert_eq!(stick(-7849), 0.0);
        assert_eq!(stick(32767), 1.0);
        assert_eq!(stick(-32768), -1.0);
        assert!(stick(20000) > 0.4 && stick(20000) < 0.6);
        assert!(stick(-20000) < -0.4);
    }

    #[test]
    fn maps_toggle_navigation_and_ignores_sticks_triggers_and_other_buttons() {
        assert_eq!(core::mem::size_of::<State>(), 16);
        assert_eq!(menu_bits(0x0204), super::super::PAD_RB | super::super::PAD_LEFT);
        assert_eq!(menu_bits(0x3103), super::super::PAD_UP | super::super::PAD_DOWN | super::super::PAD_A | super::super::PAD_B | super::super::PAD_LB);
        assert_eq!(menu_bits(0xC0F0), 0);
        assert_eq!(menu_bits(0x0008), super::super::PAD_RIGHT, "D-pad right: the search");
    }
}
