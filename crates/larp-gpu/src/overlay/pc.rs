//! (ours, C3PCINFO) What the performance panel's first rows name: this build, and the PC it runs on.
//! Everything is asked of the running PC: the card of the adapter the layer's device is on
//! (`Host::adapter`), the processor's own name and the memory installed, from Windows.

use std::sync::OnceLock;

use windows::Win32::Graphics::Dxgi::IDXGIAdapter3;

/// The build's name, as the window's title bar has it.
pub(super) const BUILD: &str = "Adg-Larp-NVIDIA";

/// The names as the panel shows them: without the maker, trademark signs and what follows the model
/// ("12th Gen Intel(R) Core(TM) i7-12700K" is "Core i7-12700K", "AMD Ryzen 7 5800X3D 8-Core
/// Processor" "Ryzen 7 5800X3D", "NVIDIA GeForce RTX 5090" "GeForce RTX 5090"). A name nothing
/// would be left of stays as it is.
fn short(name: &str) -> String {
    let mut plain = name.trim_end_matches('\0').trim().to_owned();
    for sign in ["(R)", "(r)", "(TM)", "(tm)", "(C)", "(c)"] {
        plain = plain.replace(sign, "");
    }
    let ordinal = |w: &str| {
        let digits = w.trim_end_matches(|c: char| c.is_ascii_lowercase());
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && matches!(&w[digits.len()..], "st" | "nd" | "rd" | "th")
    };
    let kept: Vec<&str> = plain
        .split_whitespace()
        // The clock ("@ 3.60GHz") and the graphics built in ("w/ Radeon 780M Graphics").
        .take_while(|w| !w.starts_with('@') && !matches!(*w, "w/" | "with"))
        .filter(|w| !matches!(*w, "Intel" | "AMD" | "NVIDIA" | "CPU" | "Processor" | "Gen") && !w.ends_with("-Core") && !w.ends_with("-Cores") && !ordinal(w))
        .collect();
    if kept.is_empty() { plain } else { kept.join(" ") }
}

/// The card the game is drawn on; `None` while the layer has no device yet.
pub(super) fn card() -> Option<&'static str> {
    static NAME: OnceLock<String> = OnceLock::new();
    if let Some(name) = NAME.get() {
        return Some(name);
    }
    let name = adapter_name(crate::host::host()?.adapter.as_ref()?)?;
    Some(NAME.get_or_init(|| name))
}

fn adapter_name(adapter: &IDXGIAdapter3) -> Option<String> {
    // SAFETY: a plain query.
    let desc = unsafe { adapter.GetDesc1() }.ok()?;
    let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
    Some(short(&String::from_utf16_lossy(&desc.Description[..len])))
}

/// The processor.
pub(super) fn processor() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        crate::dlss::registry_text(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")
            .map(|name| short(&name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "CPU".to_owned())
    })
}

/// The memory installed ("64 GB RAM"): the modules' sizes where the firmware gives them, else what
/// Windows has of it, to the nearest GB.
pub(super) fn memory() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let mut kb = 0u64;
        // SAFETY: one out value.
        let known = unsafe { windows_sys::Win32::System::SystemInformation::GetPhysicallyInstalledSystemMemory(&mut kb) } != 0;
        let bytes = if known { kb << 10 } else { crate::host::physical_ram().map_or(0, |(total, _)| total) };
        if bytes == 0 { "RAM".to_owned() } else { format!("{} GB RAM", (bytes + (1 << 29)) >> 30) }
    })
}

/// The day this program was linked (UTC, "2026-12-10"), from its own header: what tells two builds
/// of the same name apart.
pub(super) fn built() -> &'static str {
    static DAY: OnceLock<String> = OnceLock::new();
    DAY.get_or_init(|| {
        // SAFETY: the program's own module, mapped for as long as it runs: its DOS header gives the
        // PE header's offset at 0x3c, and the link time is 8 bytes into that.
        let linked = unsafe {
            let base = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()).cast::<u8>();
            if base.is_null() {
                return String::new();
            }
            let pe = base.add(0x3c).cast::<u32>().read_unaligned() as usize;
            base.add(pe + 8).cast::<u32>().read_unaligned()
        };
        day(linked)
    })
}

/// The day of a Unix time, as year-month-day.
fn day(seconds: u32) -> String {
    let mut days = seconds / 86_400;
    let leap = |y: u32| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let mut year = 1970;
    while days >= 365 + u32::from(leap(year)) {
        days -= 365 + u32::from(leap(year));
        year += 1;
    }
    let mut month = 1;
    for long in [31, 28 + u32::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < long {
            break;
        }
        days -= long;
        month += 1;
    }
    format!("{year}-{month:02}-{:02}", days + 1)
}

#[cfg(test)]
mod tests {
    use super::{adapter_name, built, day, memory, processor, short};

    /// The names Windows gives for PCs of all kinds.
    #[test]
    fn names_are_cut_to_the_model() {
        for (full, shown) in [
            ("12th Gen Intel(R) Core(TM) i7-12700K", "Core i7-12700K"),
            ("Intel(R) Core(TM) i9-9900K CPU @ 3.60GHz", "Core i9-9900K"),
            ("Intel(R) Core(TM) Ultra 9 285K", "Core Ultra 9 285K"),
            ("AMD Ryzen 7 5800X3D 8-Core Processor           ", "Ryzen 7 5800X3D"),
            ("AMD Ryzen 7 7840HS w/ Radeon 780M Graphics", "Ryzen 7 7840HS"),
            ("AMD Ryzen 5 3400G with Radeon Vega Graphics", "Ryzen 5 3400G"),
            ("AMD Ryzen Threadripper PRO 7995WX 96-Cores", "Ryzen Threadripper PRO 7995WX"),
            ("AMD FX(tm)-8350 Eight-Core Processor", "FX-8350"),
            ("NVIDIA GeForce RTX 5090", "GeForce RTX 5090"),
            ("NVIDIA GeForce RTX 4090 Laptop GPU", "GeForce RTX 4090 Laptop GPU"),
            ("AMD Radeon RX 7900 XTX", "Radeon RX 7900 XTX"),
            ("Intel(R) Arc(TM) B580 Graphics", "Arc B580 Graphics"),
            ("AMD Processor", "AMD Processor"),
        ] {
            assert_eq!(short(full), shown);
        }
    }

    #[test]
    fn a_link_time_is_its_day() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400), "2000-02-29");
        assert_eq!(day(1_735_689_599), "2024-12-31");
        assert_eq!(day(1_735_689_600), "2025-01-01");
    }

    /// This PC answers each question with something of its own (the card's as the panel asks it, by
    /// the device's adapter).
    #[test]
    fn this_pc_is_named() {
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter3, IDXGIFactory4};
        let card = crate::ported::testcard::Card::new();
        // SAFETY: plain queries.
        let adapter: IDXGIAdapter3 = unsafe {
            CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap().EnumAdapterByLuid(card.device.GetAdapterLuid()).unwrap()
        };
        let gpu = adapter_name(&adapter).unwrap();
        println!("{gpu} | {} | {} | built {}", processor(), memory(), built());
        assert!(!gpu.is_empty() && processor() != "CPU" && memory() != "RAM");
        assert!(built() >= "2026-01-01" && built() < "2100", "{}", built());
    }
}
