//! Sony's pads read over HID, so that a DualShock 4 or DualSense plays
//! without a tool that turns it into an Xbox pad (docs/topics/controls.md,
//! "PlayStation pads"). XInput keeps every slot it has: a Sony pad fills a
//! slot XInput leaves empty, the first Sony pad slot 0 and so on, so a pad a
//! tool already shows as an Xbox pad is not read twice. Seeing one also
//! picks the PlayStation button icons ([`super::super::keyglyphs`]).
//!
//! The report layouts are those Linux's `hid-playstation` driver reads and
//! writes; VIctory-xmem reads them the same way.

use super::{
    A, B, DOWN, GUIDE, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, UP, VIEW, X, Y,
};

const SONY: u16 = 0x054C;

/// A Sony pad we read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sony {
    DualShock4,
    DualSense,
}

impl Sony {
    fn of(vendor: u16, product: u16) -> Option<Sony> {
        match (vendor, product) {
            // Both revisions, and the wireless adapter.
            (SONY, 0x05C4 | 0x09CC | 0x0BA0) => Some(Sony::DualShock4),
            // DualSense and DualSense Edge.
            (SONY, 0x0CE6 | 0x0DF2) => Some(Sony::DualSense),
            _ => None,
        }
    }

    /// The feature report whose read switches a pad on Bluetooth from its
    /// short reports to the full ones.
    fn full_reports_feature(self) -> u8 {
        match self {
            Sony::DualShock4 => 0x02,
            Sony::DualSense => 0x05,
        }
    }
}

/// The D-pad of the hat: 0 up, then clockwise to 7; 8 centred.
fn hat(value: u8) -> u32 {
    match value {
        0 => UP,
        1 => UP | RIGHT,
        2 => RIGHT,
        3 => RIGHT | DOWN,
        4 => DOWN,
        5 => DOWN | LEFT,
        6 => LEFT,
        7 => LEFT | UP,
        _ => 0,
    }
}

/// A stick byte (128 at rest) to -1..1.
fn axis(value: u8) -> f32 {
    ((f32::from(value) - 128.0) / 127.0).clamp(-1.0, 1.0)
}

/// The three button bytes, by position as an Xbox pad has them: square X,
/// cross A, circle B, triangle Y, L1/R1 the shoulders, Options Menu, Share
/// (Create) and the touchpad's click View, the PS button the Xbox button
/// (ours: the mod menu).
fn buttons(first: u8, second: u8, third: u8) -> u32 {
    let mut out = hat(first & 0x0F);
    let bits = [
        (first, 0x10, X),
        (first, 0x20, A),
        (first, 0x40, B),
        (first, 0x80, Y),
        (second, 0x01, LEFT_SHOULDER),
        (second, 0x02, RIGHT_SHOULDER),
        (second, 0x10, VIEW),
        (second, 0x20, MENU),
        (second, 0x40, LEFT_STICK),
        (second, 0x80, RIGHT_STICK),
        (third, 0x01, GUIDE),
        (third, 0x02, VIEW),
    ];
    for (byte, bit, button) in bits {
        if byte & bit != 0 {
            out |= button;
        }
    }
    out
}

/// Sticks, the three button bytes, then the triggers: the DualShock 4's
/// reports and the DualSense's short Bluetooth one (`at`: the left stick).
fn buttons_then_triggers(r: &[u8], at: usize) -> Option<PadState> {
    let r = r.get(at..at + 9)?;
    Some(PadState {
        buttons: buttons(r[4], r[5], r[6]),
        left_trigger: f32::from(r[7]) / 255.0,
        right_trigger: f32::from(r[8]) / 255.0,
        left_x: axis(r[0]),
        left_y: -axis(r[1]),
        right_x: axis(r[2]),
        right_y: -axis(r[3]),
    })
}

/// Sticks, the triggers, a counter, then the button bytes: the DualSense's
/// full reports.
fn triggers_then_buttons(r: &[u8], at: usize) -> Option<PadState> {
    let r = r.get(at..at + 10)?;
    Some(PadState {
        buttons: buttons(r[7], r[8], r[9]),
        left_trigger: f32::from(r[4]) / 255.0,
        right_trigger: f32::from(r[5]) / 255.0,
        left_x: axis(r[0]),
        left_y: -axis(r[1]),
        right_x: axis(r[2]),
        right_y: -axis(r[3]),
    })
}

/// The pad in an input report (its id first); `None` for one without it.
fn report(pad: Sony, r: &[u8]) -> Option<PadState> {
    match (pad, *r.first()?) {
        // USB, 64 bytes.
        (Sony::DualSense, 0x01) if r.len() >= 64 => triggers_then_buttons(r, 1),
        // Bluetooth before the full reports.
        (Sony::DualSense, 0x01) => buttons_then_triggers(r, 1),
        (Sony::DualSense, 0x31) => triggers_then_buttons(r, 2),
        // USB, and Bluetooth before the full reports.
        (Sony::DualShock4, 0x01) => buttons_then_triggers(r, 1),
        (Sony::DualShock4, 0x11) => buttons_then_triggers(r, 3),
        _ => None,
    }
}

/// CRC-32 (IEEE), as the Bluetooth output reports end with.
fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for &byte in parts.iter().flat_map(|p| p.iter()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// The output report that sets the motors (`low` the left, heavy one;
/// `high` the right), at least `length` bytes; the lights stay as they are.
fn rumble_report(pad: Sony, bluetooth: bool, length: usize, low: u16, high: u16) -> Vec<u8> {
    let (low, high) = ((low >> 8) as u8, (high >> 8) as u8);
    let mut r = vec![0u8; length.max(if bluetooth { 78 } else { 32 })];
    // Where the flags, then the motors, start.
    let common = match (pad, bluetooth) {
        (Sony::DualSense, false) => {
            r[0] = 0x02;
            1
        }
        (Sony::DualSense, true) => {
            r[0] = 0x31;
            r[2] = 0x10;
            3
        }
        (Sony::DualShock4, false) => {
            r[0] = 0x05;
            1
        }
        (Sony::DualShock4, true) => {
            r[0] = 0x11;
            r[1] = 0xC0;
            3
        }
    };
    // DualSense: the compatible vibration; DualShock 4: the motors only.
    let motors = match pad {
        Sony::DualSense => {
            r[common] = 0x03;
            common + 2
        }
        Sony::DualShock4 => {
            r[common] = 0x01;
            common + 3
        }
    };
    r[motors] = high;
    r[motors + 1] = low;
    if bluetooth {
        let end = r.len() - 4;
        let crc = crc32(&[&[0xA2], &r[..end]]);
        r[end..].copy_from_slice(&crc.to_le_bytes());
    }
    r
}

/// `VICTORY_SONY_PAD=0`: Sony pads are not read (a tool turns them into
/// Xbox pads instead).
fn on() -> bool {
    std::env::var_os("VICTORY_SONY_PAD").is_none_or(|v| v != "0")
}

#[cfg(windows)]
pub(super) use host::{pad, rumble, start};

/// The kind of the first Sony pad seen since the start, if any.
pub(crate) fn seen() -> Option<Sony> {
    match SEEN.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Some(Sony::DualShock4),
        2 => Some(Sony::DualSense),
        _ => None,
    }
}

static SEEN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[cfg(windows)]
mod host {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData,
        HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData, HidP_GetCaps,
        PHIDP_PREPARSED_DATA,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
    };
    use windows_sys::core::GUID;

    use super::super::lock;
    use super::*;

    /// How often new pads are looked for.
    const RESCAN: Duration = Duration::from_secs(2);

    struct Handle(HANDLE);

    // SAFETY: a file handle may be used from any thread.
    unsafe impl Send for Handle {}
    // SAFETY: as above; the reader and the writer have a handle each.
    unsafe impl Sync for Handle {}

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: our own handle, closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    impl Handle {
        fn open(path: &[u16], access: u32) -> Option<Handle> {
            // SAFETY: a NUL-terminated path.
            let h = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    access,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            (h != INVALID_HANDLE_VALUE).then_some(Handle(h))
        }
    }

    /// One pad: its latest state while connected, and how to set its motors.
    struct Pad {
        path: Vec<u16>,
        kind: Sony,
        state: Mutex<Option<PadState>>,
        connected: AtomicBool,
        /// The handle output reports go through, whether on Bluetooth, the
        /// output report's length, and the motors last sent.
        output: Option<(Handle, bool, usize)>,
        motors: Mutex<(u16, u16)>,
    }

    static PADS: Mutex<Vec<Arc<Pad>>> = Mutex::new(Vec::new());

    /// Starts looking for Sony pads (once; not with `VICTORY_SONY_PAD=0`).
    pub(in super::super) fn start() {
        static STARTED: AtomicBool = AtomicBool::new(false);
        if STARTED.swap(true, Ordering::Relaxed) {
            return;
        }
        if !on() {
            tracing::info!("PlayStation pads: not read (VICTORY_SONY_PAD=0)");
            return;
        }
        let spawned = std::thread::Builder::new().name("victory sony pads".into()).spawn(scan);
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "PlayStation pads: the thread looking for them did not start");
        }
    }

    /// The `n`th connected Sony pad's state (`n` counts from 0).
    pub(in super::super) fn pad(n: usize) -> Option<PadState> {
        let pads = lock(&PADS);
        let pad = pads.iter().filter(|p| p.connected.load(Ordering::Relaxed)).nth(n)?;
        let state = *lock(&pad.state);
        // Connected, nothing read yet: a pad at rest.
        Some(state.unwrap_or_default())
    }

    /// Sets the `n`th connected Sony pad's motors.
    pub(in super::super) fn rumble(n: usize, low: u16, high: u16) {
        let pad = lock(&PADS).iter().filter(|p| p.connected.load(Ordering::Relaxed)).nth(n).cloned();
        let Some(pad) = pad else { return };
        let Some((handle, bluetooth, length)) = &pad.output else { return };
        {
            let mut last = lock(&pad.motors);
            if *last == (low, high) {
                return;
            }
            *last = (low, high);
        }
        let report = rumble_report(pad.kind, *bluetooth, *length, low, high);
        let mut written = 0;
        // SAFETY: the report outlives the call; a failed write (the pad went
        // away) is noticed by its reader.
        unsafe {
            WriteFile(handle.0, report.as_ptr(), report.len() as u32, &mut written, std::ptr::null_mut())
        };
    }

    /// Looks for new pads for as long as the process runs.
    fn scan() {
        loop {
            for path in hid_paths() {
                let known = lock(&PADS).iter().any(|p| p.path == path && p.connected.load(Ordering::Relaxed));
                // XInput's own devices (`IG_` in the path): XInput reads them.
                if known || String::from_utf16_lossy(&path).to_ascii_lowercase().contains("ig_") {
                    continue;
                }
                let Some((pad, length, read)) = open(&path) else { continue };
                let pad = Arc::new(pad);
                {
                    let mut list = lock(&PADS);
                    list.retain(|p| p.connected.load(Ordering::Relaxed));
                    list.push(Arc::clone(&pad));
                }
                let spawned = std::thread::Builder::new()
                    .name("victory sony pad".into())
                    .spawn(move || listen(&pad, length, &read));
                if let Err(e) = spawned {
                    tracing::warn!(error = %e, "PlayStation pad: not read (no thread)");
                }
            }
            std::thread::sleep(RESCAN);
        }
    }

    /// Opens the device at `path` if it is a Sony pad: the pad, its input
    /// report's length, and the handle reports are read through.
    fn open(path: &[u16]) -> Option<(Pad, usize, Handle)> {
        let read = Handle::open(path, GENERIC_READ | GENERIC_WRITE).or_else(|| Handle::open(path, GENERIC_READ))?;
        let mut attributes = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        // SAFETY: a valid handle and out pointer.
        if !unsafe { HidD_GetAttributes(read.0, &mut attributes) } {
            return None;
        }
        let kind = Sony::of(attributes.VendorID, attributes.ProductID)?;
        let mut preparsed: PHIDP_PREPARSED_DATA = 0;
        // SAFETY: as above.
        if !unsafe { HidD_GetPreparsedData(read.0, &mut preparsed) } {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        // SAFETY: this device's preparsed data, freed right after.
        let status = unsafe { HidP_GetCaps(preparsed, &mut caps) };
        // SAFETY: ours, freed once.
        unsafe { HidD_FreePreparsedData(preparsed) };
        // The pad's collection (generic desktop, gamepad), not its others.
        if status != HIDP_STATUS_SUCCESS || caps.UsagePage != 0x01 || caps.Usage != 0x05 {
            return None;
        }
        let name = String::from_utf16_lossy(path).to_ascii_lowercase();
        // The Bluetooth HID service's id in the path, or the long reports.
        let bluetooth = name.contains("00001124-0000-1000-8000-00805f9b34fb") || caps.InputReportByteLength > 64;
        if bluetooth {
            let mut feature = [0u8; 64];
            feature[0] = kind.full_reports_feature();
            // SAFETY: room for the report.
            unsafe { HidD_GetFeature(read.0, feature.as_mut_ptr().cast(), feature.len() as u32) };
        }
        let output = Handle::open(path, GENERIC_READ | GENERIC_WRITE)
            .map(|h| (h, bluetooth, usize::from(caps.OutputReportByteLength)));
        SEEN.compare_exchange(0, if kind == Sony::DualShock4 { 1 } else { 2 }, Ordering::Relaxed, Ordering::Relaxed)
            .ok();
        tracing::info!(
            pad = ?kind,
            product = format_args!("{:04x}", attributes.ProductID),
            bluetooth,
            rumble = output.is_some(),
            "PlayStation pad connected"
        );
        let pad = Pad {
            path: path.to_vec(),
            kind,
            state: Mutex::new(None),
            connected: AtomicBool::new(true),
            output,
            motors: Mutex::new((0, 0)),
        };
        Some((pad, usize::from(caps.InputReportByteLength), read))
    }

    /// Reads the pad's reports until it goes away.
    fn listen(pad: &Pad, length: usize, read: &Handle) {
        let mut buf = vec![0u8; length.max(1)];
        loop {
            let mut got = 0;
            // SAFETY: room for one report.
            let ok = unsafe { ReadFile(read.0, buf.as_mut_ptr(), buf.len() as u32, &mut got, std::ptr::null_mut()) } != 0;
            if !ok || got == 0 {
                break;
            }
            if let Some(state) = report(pad.kind, &buf[..got as usize]) {
                *lock(&pad.state) = Some(state);
            }
        }
        pad.connected.store(false, Ordering::Relaxed);
        tracing::info!(pad = ?pad.kind, "PlayStation pad disconnected");
    }

    /// The device paths of every present HID interface, NUL-terminated.
    fn hid_paths() -> Vec<Vec<u16>> {
        let mut guid = GUID::from_u128(0);
        let mut paths = Vec::new();
        // SAFETY: SetupAPI enumeration into buffers we own; the list is
        // destroyed at the end.
        unsafe {
            HidD_GetHidGuid(&mut guid);
            let set = SetupDiGetClassDevsW(&guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set == INVALID_HANDLE_VALUE as _ {
                return paths;
            }
            for index in 0.. {
                let mut interface =
                    SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
                if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &guid, index, &mut interface) == 0 {
                    break;
                }
                let mut size = 0;
                SetupDiGetDeviceInterfaceDetailW(set, &interface, std::ptr::null_mut(), 0, &mut size, std::ptr::null_mut());
                if size < 8 {
                    continue;
                }
                // u32-aligned: cbSize, then the path.
                let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
                let detail = buffer.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(set, &interface, detail, size, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                    continue;
                }
                let start = std::ptr::addr_of!((*detail).DevicePath).cast::<u16>();
                let path = std::slice::from_raw_parts(start, (size as usize - 4) / 2);
                let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
                paths.push(path[..end].iter().copied().chain([0]).collect());
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DualSense USB report: sticks, triggers, counter, buttons.
    fn dualsense_usb(sticks: [u8; 4], triggers: [u8; 2], b: [u8; 3]) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = 0x01;
        r[1..5].copy_from_slice(&sticks);
        r[5..7].copy_from_slice(&triggers);
        r[8..11].copy_from_slice(&b);
        r
    }

    #[test]
    fn a_dualsense_on_usb_reads_as_an_xbox_pad() {
        // Cross and the hat up-right; R1 and Options; the PS button.
        let r = dualsense_usb([128, 0, 255, 128], [0, 255], [0x21, 0x22, 0x01]);
        let p = report(Sony::DualSense, &r).unwrap();
        assert_eq!(p.buttons, A | UP | RIGHT | RIGHT_SHOULDER | MENU | GUIDE);
        assert_eq!((p.left_x, p.left_y, p.right_x), (0.0, 1.0, 1.0));
        assert_eq!((p.left_trigger, p.right_trigger), (0.0, 1.0));
        // Centred hat (8): no D-pad.
        let r = dualsense_usb([128; 4], [0; 2], [0x08, 0, 0x02]);
        assert_eq!(report(Sony::DualSense, &r).unwrap().buttons, VIEW);
    }

    #[test]
    fn both_pads_read_on_bluetooth() {
        // DualSense full Bluetooth report: id 0x31, a byte, then as on USB.
        let mut r = vec![0u8; 78];
        r[0] = 0x31;
        r[2..6].copy_from_slice(&[128, 128, 128, 128]);
        r[9..12].copy_from_slice(&[0x18, 0x01, 0]);
        assert_eq!(report(Sony::DualSense, &r).unwrap().buttons, X | LEFT_SHOULDER);
        // DualShock 4 on USB (0x01) and full Bluetooth (0x11, two bytes on).
        let mut ds4 = vec![0u8; 64];
        ds4[0] = 0x01;
        ds4[1..5].copy_from_slice(&[128, 128, 128, 128]);
        ds4[5..8].copy_from_slice(&[0x44, 0x40, 0]);
        ds4[8..10].copy_from_slice(&[255, 0]);
        let p = report(Sony::DualShock4, &ds4).unwrap();
        assert_eq!(p.buttons, B | DOWN | LEFT_STICK);
        assert_eq!(p.left_trigger, 1.0);
        let mut bt = vec![0u8; 78];
        bt[0] = 0x11;
        bt[3..7].copy_from_slice(&[128, 128, 128, 128]);
        bt[7..10].copy_from_slice(&[0x88, 0x80, 0]);
        assert_eq!(report(Sony::DualShock4, &bt).unwrap().buttons, Y | RIGHT_STICK);
        // A report without the pad.
        assert_eq!(report(Sony::DualShock4, &[0x05, 0, 0]), None);
    }

    #[test]
    fn the_crc_is_ieee_crc_32() {
        assert_eq!(crc32(&[b"123456789"]), 0xCBF4_3926);
    }

    #[test]
    fn rumble_reports_put_the_motors_where_the_pads_read_them() {
        let r = rumble_report(Sony::DualSense, false, 48, 0x8000, 0xFF00);
        assert_eq!((r[0], r[1], r[3], r[4], r.len()), (0x02, 0x03, 0xFF, 0x80, 48));
        let r = rumble_report(Sony::DualShock4, false, 32, 0x1000, 0x2000);
        assert_eq!((r[0], r[1], r[4], r[5]), (0x05, 0x01, 0x20, 0x10));
        let r = rumble_report(Sony::DualShock4, true, 78, 0x1000, 0x2000);
        assert_eq!((r[0], r[1], r[3], r[6], r[7]), (0x11, 0xC0, 0x01, 0x20, 0x10));
        let crc = crc32(&[&[0xA2], &r[..74]]);
        assert_eq!(r[74..], crc.to_le_bytes());
    }

    #[test]
    fn sony_pads_are_known_by_vendor_and_product() {
        assert_eq!(Sony::of(0x054C, 0x09CC), Some(Sony::DualShock4));
        assert_eq!(Sony::of(0x054C, 0x0CE6), Some(Sony::DualSense));
        assert_eq!(Sony::of(0x045E, 0x0B12), None);
    }
}
