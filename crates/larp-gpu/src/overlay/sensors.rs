//! C3MENU3: what the F3 stats ([`super::stats`]) ask of Windows and of the card's driver: the processor's loads and
//! its make-up, the process's times and reads, the display's rate, and the card's clock, temperature, power and fan.
//!
//! Each is asked on the stats' own thread, never on one of the title's. What a PC does not tell is `None`.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessIoCounters, GetProcessTimes, IO_COUNTERS};

// --------------------------------------------------------------------------------------------------------------------
// The processor and the process
// --------------------------------------------------------------------------------------------------------------------

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, out: *mut c_void, len: u32, filled: *mut u32) -> i32;
}

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`: a logical processor's times so far, 100 ns.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorTimes {
    idle: i64,
    /// With the idle time in it.
    kernel: i64,
    user: i64,
    _dpc: i64,
    _interrupt: i64,
    _interrupts: u32,
}

/// Each logical processor's time so far, 100 ns: idle, and all of it; empty where Windows does not say.
pub(super) fn processor_times() -> Vec<[u64; 2]> {
    /// `SystemProcessorPerformanceInformation`.
    const TIMES: u32 = 8;
    let mut of = [ProcessorTimes::default(); 64];
    let mut filled = 0u32;
    // SAFETY: our array and its size; the call fills whole entries of it.
    let status = unsafe { NtQuerySystemInformation(TIMES, of.as_mut_ptr().cast(), size_of_val(&of) as u32, &mut filled) };
    if status < 0 {
        return Vec::new();
    }
    let n = (filled as usize / size_of::<ProcessorTimes>()).min(of.len());
    of[..n].iter().map(|t| [t.idle as u64, (t.kernel + t.user) as u64]).collect()
}

fn ticks(t: FILETIME) -> u64 {
    u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
}

/// The process's start (100 ns since 1601) and its processor time so far on all its threads (100 ns).
pub(super) fn process_times() -> Option<[u64; 2]> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut start, mut end, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process, four out values.
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut start, &mut end, &mut kernel, &mut user) } != 0;
    ok.then(|| [ticks(start), ticks(kernel) + ticks(user)])
}

/// How long the process has run, seconds.
pub(super) fn running_for() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    let [start, _] = process_times()?;
    let mut now = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    // SAFETY: one out value.
    unsafe { GetSystemTimeAsFileTime(&mut now) };
    Some(ticks(now).saturating_sub(start) / 10_000_000)
}

/// What the process has read so far, of files and all else read by handle: how many reads, and bytes.
pub(super) fn reads() -> Option<[u64; 2]> {
    // SAFETY: plain numbers the call fills.
    let mut c: IO_COUNTERS = unsafe { std::mem::zeroed() };
    // SAFETY: our own process, one out structure.
    let ok = unsafe { GetProcessIoCounters(GetCurrentProcess(), &mut c) } != 0;
    ok.then_some([c.ReadOperationCount, c.ReadTransferCount])
}

/// The process's committed memory, bytes.
pub(super) fn committed() -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    // SAFETY: plain numbers the call fills.
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: our own process, a structure of the size it says.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0;
    ok.then_some(c.PagefileUsage as u64)
}

/// What the processor is made of.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Topology {
    /// Its cores by their kind, the fastest kind first.
    pub(super) cores: Vec<u32>,
    pub(super) threads: u32,
    /// The bytes of each of its third-level caches.
    pub(super) caches: Vec<u64>,
}

impl Topology {
    /// As Windows describes it (`GetLogicalProcessorInformationEx`).
    pub(super) fn of_this_pc() -> Option<Topology> {
        use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationAll};
        let mut len = 0u32;
        // SAFETY: asks for the length only.
        unsafe { GetLogicalProcessorInformationEx(RelationAll, std::ptr::null_mut(), &mut len) };
        // (In 8-byte words: the entries hold 8-byte masks.)
        let mut words = vec![0u64; (len as usize).div_ceil(8)];
        // SAFETY: a buffer of the length it asked for.
        if len == 0 || unsafe { GetLogicalProcessorInformationEx(RelationAll, words.as_mut_ptr().cast(), &mut len) } == 0 {
            return None;
        }
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).take(len as usize).collect();
        Topology::read(&bytes)
    }

    /// Reads the entries (`SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX`): cores and caches.
    fn read(bytes: &[u8]) -> Option<Topology> {
        let word = |at: usize, n: usize| -> Option<u64> {
            Some(bytes.get(at..at + n)?.iter().rev().fold(0, |v, &b| v << 8 | u64::from(b)))
        };
        let mut t = Topology::default();
        let mut kinds = std::collections::BTreeMap::<u8, u32>::new();
        let mut at = 0;
        while let (Some(relation), Some(size)) = (word(at, 4), word(at + 4, 4)) {
            if size < 8 {
                break;
            }
            match relation {
                // A core: its kind, how many groups' masks follow, the masks (16 bytes each).
                0 => {
                    *kinds.entry(word(at + 9, 1)? as u8).or_default() += 1;
                    for k in 0..word(at + 30, 2)? as usize {
                        t.threads += word(at + 32 + 16 * k, 8)?.count_ones();
                    }
                }
                // A cache: its level and its size.
                2 if word(at + 8, 1)? == 3 => t.caches.push(word(at + 12, 4)?),
                _ => {}
            }
            at += size as usize;
        }
        t.cores = kinds.into_values().rev().collect();
        (!t.cores.is_empty()).then_some(t)
    }

    /// "16 cores · 32 threads · L3 96 + 96 MB".
    pub(super) fn text(&self) -> String {
        let all: u32 = self.cores.iter().sum();
        let mut out = match self.cores[..] {
            [fast, .., slow] => format!("{all} cores ({fast} fast, {slow} small)"),
            _ => format!("{all} cores"),
        };
        out += &format!(" · {} threads", self.threads);
        let mb: Vec<u64> = self.caches.iter().map(|b| b >> 20).collect();
        match mb[..] {
            [] => {}
            [first, _, _, ..] if mb.iter().all(|&m| m == first) => out += &format!(" · L3 {} × {first} MB", mb.len()),
            _ => out += &format!(" · L3 {} MB", mb.iter().map(u64::to_string).collect::<Vec<_>>().join(" + ")),
        }
        out
    }
}

/// The refresh rate of the display the picture's window is on.
pub(super) fn refresh_hz(window: HWND) -> Option<f32> {
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MONITORINFOEXW, MonitorFromWindow,
    };
    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() },
        ..Default::default()
    };
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: plain queries (a stale window answers the nearest monitor); structures of ours of the size they say.
    let found = unsafe {
        GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), (&raw mut info).cast::<MONITORINFO>()).as_bool()
            && EnumDisplaySettingsW(windows::core::PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool()
    };
    // (0 and 1 stand for "the hardware's default".)
    (found && mode.dmDisplayFrequency > 1).then_some(mode.dmDisplayFrequency as f32)
}

// --------------------------------------------------------------------------------------------------------------------
// The card
// --------------------------------------------------------------------------------------------------------------------

/// The card's own sensors now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Reading {
    /// Its busy share, percent.
    pub(super) load: Option<f32>,
    pub(super) clock_mhz: Option<f32>,
    pub(super) celsius: Option<f32>,
    pub(super) watts: Option<f32>,
    pub(super) watts_most: Option<f32>,
    /// Of its most, percent (a card that tells no watts).
    pub(super) power_percent: Option<f32>,
    pub(super) fan_percent: Option<f32>,
    pub(super) fan_rpm: Option<f32>,
    /// Its memory, all of it and what everything that runs holds, bytes.
    pub(super) memory: Option<[u64; 2]>,
}

/// Who answers for the card: NVIDIA's library, else Windows' own counters (what Task Manager shows).
pub(super) struct Card {
    nvml: Option<Nvml>,
    kernel: Option<Kernel>,
}

impl Card {
    /// For the card of `luid`; `nvidia`: its maker is NVIDIA.
    pub(super) fn new(luid: [u32; 2], nvidia: bool) -> Card {
        let kernel = Kernel::open(luid);
        let nvml = if nvidia { Nvml::open(kernel.as_ref().and_then(Kernel::address)) } else { None };
        Card { nvml, kernel }
    }

    pub(super) fn read(&self) -> Reading {
        match (&self.nvml, &self.kernel) {
            (Some(nvml), _) => nvml.read(),
            (None, Some(kernel)) => kernel.read(),
            _ => Reading::default(),
        }
    }

    /// The driver's version as its maker writes it.
    pub(super) fn driver(&self) -> Option<String> {
        self.nvml.as_ref()?.driver()
    }

    /// Who answers, for the log.
    pub(super) fn source(&self) -> &'static str {
        match (&self.nvml, &self.kernel) {
            (Some(_), _) => "NVML",
            (None, Some(_)) => "Windows' counters",
            _ => "none",
        }
    }
}

type NvmlCall<T> = unsafe extern "C" fn(*mut c_void, *mut T) -> i32;

/// NVIDIA's management library (`nvml.dll`, the driver's, in the system's folder): looked for when the stats first show
/// a card of theirs.
struct Nvml {
    device: *mut c_void,
    driver: Option<unsafe extern "C" fn(*mut u8, u32) -> i32>,
    utilization: Option<NvmlCall<[u32; 2]>>,
    clock: Option<unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32>,
    temperature: Option<unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32>,
    power: Option<NvmlCall<u32>>,
    limit: Option<NvmlCall<u32>>,
    fan: Option<NvmlCall<u32>>,
    memory: Option<NvmlCall<[u64; 3]>>,
}

/// The export `name` of `module` as a function of type `F`.
///
/// # Safety
/// `F` must be a function pointer of that export's signature.
unsafe fn export<F: Copy>(module: *mut c_void, name: &std::ffi::CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    // SAFETY: a loaded module (never let go) and a terminated name; `F` is the caller's to answer for.
    unsafe { GetProcAddress(module, name.as_ptr().cast()).map(|f| std::mem::transmute_copy::<_, F>(&f)) }
}

fn library(name: &str) -> Option<*mut c_void> {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: a terminated name, looked for in the system's folder only.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    (!module.is_null()).then_some(module)
}

impl Nvml {
    /// The card at `bus`, `device` and `function` of the PCI bus; the only one there is where that is not known.
    fn open(address: Option<[u32; 3]>) -> Option<Nvml> {
        let module = library("nvml.dll")?;
        // SAFETY: each is NVML's function of that name, with its signature from NVIDIA's `nvml.h`; the handles are
        // NVML's own, valid until it is shut down, which is never.
        unsafe {
            let init = export::<unsafe extern "C" fn() -> i32>(module, c"nvmlInit_v2")?;
            if init() != 0 {
                return None;
            }
            let mut device = std::ptr::null_mut();
            let by_bus = export::<unsafe extern "C" fn(*const u8, *mut *mut c_void) -> i32>(module, c"nvmlDeviceGetHandleByPciBusId_v2");
            let found = address.zip(by_bus).is_some_and(|([bus, slot, function], by_bus)| {
                let id = format!("00000000:{bus:02X}:{slot:02X}.{function:X}\0");
                by_bus(id.as_ptr(), &mut device) == 0
            });
            if !found {
                let count = export::<unsafe extern "C" fn(*mut u32) -> i32>(module, c"nvmlDeviceGetCount_v2")?;
                let by_index = export::<unsafe extern "C" fn(u32, *mut *mut c_void) -> i32>(module, c"nvmlDeviceGetHandleByIndex_v2")?;
                let mut n = 0;
                if count(&mut n) != 0 || n != 1 || by_index(0, &mut device) != 0 {
                    return None;
                }
            }
            Some(Nvml {
                device,
                driver: export(module, c"nvmlSystemGetDriverVersion"),
                utilization: export(module, c"nvmlDeviceGetUtilizationRates"),
                clock: export(module, c"nvmlDeviceGetClockInfo"),
                temperature: export(module, c"nvmlDeviceGetTemperature"),
                power: export(module, c"nvmlDeviceGetPowerUsage"),
                limit: export(module, c"nvmlDeviceGetEnforcedPowerLimit"),
                fan: export(module, c"nvmlDeviceGetFanSpeed"),
                memory: export(module, c"nvmlDeviceGetMemoryInfo"),
            })
        }
    }

    fn ask<T: Copy + Default>(&self, call: Option<NvmlCall<T>>) -> Option<T> {
        let mut out = T::default();
        // SAFETY: NVML's function for a device ([`Nvml::open`]) with one out value of the type it fills.
        let status = unsafe { call?(self.device, &mut out) };
        (status == 0).then_some(out)
    }

    /// [`Nvml::ask`] for a call that takes which one: a clock, a sensor.
    fn ask_of(&self, call: Option<unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32>, which: u32) -> Option<u32> {
        let mut out = 0;
        // SAFETY: as [`Nvml::ask`].
        let status = unsafe { call?(self.device, which, &mut out) };
        (status == 0).then_some(out)
    }

    fn read(&self) -> Reading {
        Reading {
            load: self.ask(self.utilization).map(|[card, _memory]| card as f32),
            // `NVML_CLOCK_GRAPHICS`, `NVML_TEMPERATURE_GPU`: both 0.
            clock_mhz: self.ask_of(self.clock, 0).map(|v| v as f32),
            celsius: self.ask_of(self.temperature, 0).map(|v| v as f32),
            watts: self.ask(self.power).map(|mw| mw as f32 / 1e3),
            watts_most: self.ask(self.limit).map(|mw| mw as f32 / 1e3),
            power_percent: None,
            fan_percent: self.ask(self.fan).map(|v| v as f32),
            fan_rpm: None,
            // Total, free, used.
            memory: self.ask(self.memory).map(|[all, _, used]| [all, used]),
        }
    }

    fn driver(&self) -> Option<String> {
        let mut text = [0u8; 80];
        // SAFETY: our buffer and its length; NVML ends the text within it.
        let status = unsafe { self.driver?(text.as_mut_ptr(), text.len() as u32) };
        let len = text.iter().position(|&b| b == 0)?;
        (status == 0 && len > 0).then(|| String::from_utf8_lossy(&text[..len]).into_owned())
    }
}

/// Windows' own counters of a card, which any maker's driver fills (`d3dkmthk.h`; what Task Manager shows).
struct Kernel {
    adapter: u32,
    query: unsafe extern "system" fn(*mut KernelQuery) -> i32,
}

/// `D3DKMT_OPENADAPTERFROMLUID`.
#[repr(C)]
struct KernelOpen {
    luid: [u32; 2],
    adapter: u32,
}

/// `D3DKMT_QUERYADAPTERINFO`.
#[repr(C)]
struct KernelQuery {
    adapter: u32,
    what: u32,
    data: *mut c_void,
    len: u32,
}

/// `D3DKMT_ADAPTER_PERFDATA`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterFigures {
    _index: u32,
    /// The memory's clocks and what went over it and the bus.
    _memory: [u64; 5],
    fan_rpm: u32,
    /// Tenths of a percent, and of a degree.
    power: u32,
    temperature: u32,
    _state: u8,
}

/// `D3DKMT_NODE_PERFDATA`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NodeFigures {
    /// The engine asked for: 0, the one that draws.
    _engine: u32,
    _index: u32,
    hz: u64,
    _most: [u64; 2],
    _volts: [u32; 3],
    _latency: u64,
}

const _: () = assert!(size_of::<AdapterFigures>() == 64 && size_of::<NodeFigures>() == 56 && size_of::<ProcessorTimes>() == 48);

impl Kernel {
    fn open(luid: [u32; 2]) -> Option<Kernel> {
        let module = library("gdi32.dll")?;
        // SAFETY: gdi32's exports of those names, with their signatures from `d3dkmthk.h`.
        unsafe {
            let open = export::<unsafe extern "system" fn(*mut KernelOpen) -> i32>(module, c"D3DKMTOpenAdapterFromLuid")?;
            let query = export(module, c"D3DKMTQueryAdapterInfo")?;
            let mut of = KernelOpen { luid, adapter: 0 };
            (open(&mut of) >= 0).then_some(Kernel { adapter: of.adapter, query })
        }
    }

    fn ask<T: Copy + Default>(&self, what: u32) -> Option<T> {
        let mut out = T::default();
        let mut q = KernelQuery { adapter: self.adapter, what, data: (&raw mut out).cast(), len: size_of::<T>() as u32 };
        // SAFETY: an open adapter and a structure of the size the question's answer has.
        (unsafe { (self.query)(&mut q) } >= 0).then_some(out)
    }

    /// Where the card is on the PCI bus: bus, device, function.
    fn address(&self) -> Option<[u32; 3]> {
        /// `KMTQAITYPE_ADAPTERADDRESS`.
        const ADDRESS: u32 = 6;
        self.ask(ADDRESS)
    }

    /// A figure of 0 is one the driver does not fill.
    fn read(&self) -> Reading {
        /// `KMTQAITYPE_NODEPERFDATA`, `KMTQAITYPE_ADAPTERPERFDATA`.
        const NODE: u32 = 61;
        const ADAPTER: u32 = 62;
        let some = |v: f32| (v > 0.0).then_some(v);
        let a = self.ask::<AdapterFigures>(ADAPTER).unwrap_or_default();
        let n = self.ask::<NodeFigures>(NODE).unwrap_or_default();
        Reading {
            clock_mhz: some(n.hz as f32 / 1e6),
            celsius: some(a.temperature as f32 / 10.0),
            power_percent: some(a.power as f32 / 10.0),
            fan_rpm: some(a.fan_rpm as f32),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This PC's processor: as many loads as threads, times that go on.
    #[test]
    fn this_processor_says_what_it_does() {
        let t = Topology::of_this_pc().unwrap();
        println!("{}", t.text());
        let before = processor_times();
        assert_eq!(before.len(), t.threads as usize);
        assert!(!t.caches.is_empty() && t.cores.iter().sum::<u32>() <= t.threads);
        let (p, r) = (process_times().unwrap(), reads().unwrap());
        let began = std::time::Instant::now();
        while began.elapsed().as_millis() < 60 {
            std::hint::spin_loop();
        }
        std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let after = processor_times();
        for (b, a) in before.iter().zip(&after) {
            assert!(a[0] >= b[0] && a[1] >= b[1] && a[1] - b[1] >= a[0] - b[0]);
        }
        assert!(process_times().unwrap()[1] > p[1], "the process has run");
        let r2 = reads().unwrap();
        assert!(r2[0] > r[0] && r2[1] >= r[1] + 1_000_000, "its own file was read: {r:?} {r2:?}");
        assert!(running_for().unwrap() < 86_400 && committed().unwrap() > 1 << 20);
    }

    /// A core of two threads and a small one of one, and two third-level caches, as Windows lays them out.
    #[test]
    fn the_processors_make_up_is_read() {
        let entry = |relation: u32, size: usize, set: &[(usize, &[u8])]| {
            let mut e = vec![0u8; size];
            e[..4].copy_from_slice(&relation.to_le_bytes());
            e[4..8].copy_from_slice(&(size as u32).to_le_bytes());
            for (at, bytes) in set {
                e[*at..*at + bytes.len()].copy_from_slice(bytes);
            }
            e
        };
        let core = |kind: u8, mask: u64| entry(0, 48, &[(9, &[kind]), (30, &[1, 0]), (32, &mask.to_le_bytes())]);
        let cache = |level: u8, bytes: u32| entry(2, 56, &[(8, &[level]), (12, &bytes.to_le_bytes())]);
        let all = [core(0, 0b100), core(1, 0b11), cache(1, 32 << 10), cache(3, 96 << 20), cache(3, 32 << 20)].concat();
        let t = Topology::read(&all).unwrap();
        assert_eq!(t, Topology { cores: vec![1, 1], threads: 3, caches: vec![96 << 20, 32 << 20] });
        assert_eq!(t.text(), "2 cores (1 fast, 1 small) · 3 threads · L3 96 + 32 MB");
        let many = Topology { cores: vec![32], threads: 64, caches: vec![32 << 20; 4] };
        assert_eq!(many.text(), "32 cores · 64 threads · L3 4 × 32 MB");
        assert_eq!(Topology::read(&[]), None);
    }

    /// This PC's card answers, and Windows' counters agree with its maker's library where both do.
    #[test]
    fn this_card_says_how_it_is() {
        let card = crate::ported::testcard::Card::new();
        // SAFETY: plain queries.
        let luid = unsafe { card.device.GetAdapterLuid() };
        let luid = [luid.LowPart, luid.HighPart as u32];
        let kernel = Kernel::open(luid).expect("the adapter");
        let own = kernel.read();
        println!("Windows' counters: {own:?} at {:?}", kernel.address());
        let all = Card::new(luid, true);
        let r = all.read();
        println!("{}: {r:?}, driver {:?}", all.source(), all.driver());
        if all.nvml.is_none() {
            return;
        }
        assert!(all.driver().is_some_and(|d| d.contains('.')));
        assert!(r.load.is_some_and(|l| l <= 100.0) && r.clock_mhz.is_some_and(|c| c > 100.0));
        assert!(r.memory.is_some_and(|[all, used]| used < all && all > 1 << 30));
        if let (Some(a), Some(b)) = (own.celsius, r.celsius) {
            assert!((a - b).abs() <= 6.0, "{a} and {b} degrees");
        }
    }
}
