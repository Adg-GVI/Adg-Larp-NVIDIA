//! Ours (CGBJ, not larp's): a picture of the screen's shape (`VICTORY_WIDE`), so a 21:9
//! screen gets a 21:9 output instead of a 16:9 one stretched over it
//! (docs/topics/display.md "Output and render sizes").
//!
//! The title picks its output from five fixed 16:9 modes of its own, a table in its read-only
//! data of {width, height, refresh numerator, denominator} from 1280x720 to 3840x2160
//! (image+0x615c0c0); larp's `resolution` option (`LARP_RESOLUTION`) offers those five. The
//! output size, the render size and the camera's aspect all come from the mode picked. Run
//! larpplay3 (play-20261206-033728): "ui layout output 3840x2160" and "swap chain: presenting
//! to a window width=3840 height=2160" on a 3440x1440 screen, the picture stretched over it.
//!
//! So the table's largest mode is made the screen's shape ([`Output::for_screen`]): `screen`
//! (the default) 4296x1800 on a 3440x1440 screen, whose two display buffers take the 4K's
//! 64 KiB tiles, so the back-buffer block's stock budget holds them; `native` the screen's own
//! size; `WxH`; `off` the title's. The run's settings block is given that size at each apply,
//! and the title's UI plane stays off, as at 4K (larp-hle `settings.rs` `ui_layout`, marked
//! C3EXTRAS); larp's back-buffer budget is the use of two buffers of that size (`apps/larp`
//! `hooks.rs` `backbuffer_budget_for`, marked C3EXTRAS).
//!
//! The front end's screen viewports (account picker, menus, loading screens) take their size
//! from the graphics record's UI size (+0x134), the start's resolution, never updated; they
//! are pointed at its current resolution (+0x114) instead ([`WINDOW_LOAD`]).
//!
//! Every site is compared byte for byte first; another build is left alone.

use std::sync::OnceLock;

/// The mode table and what it holds in the retail build.
const TABLE: usize = 0x615_c0c0;
const MODES: [[u32; 4]; 5] = [
    [1280, 720, 60, 1],
    [1664, 936, 60, 1],
    [1920, 1080, 60, 1],
    [2560, 1440, 60, 1],
    [3840, 2160, 60, 1],
];

/// The back-buffer block on Series X (`tex_backbuffers_create_q`'s stock budget, larp-game
/// `Capacities::backbuffer_budget`): 64 MiB. A size whose two buffers do not fit half of it
/// is never given, as in cores 1 and 2.
pub const ARENA: u64 = 0x400_0000;
pub const DISPLAY_MOST: u64 = ARENA / 2;
/// The title breaks when 2 MiB or more of the block is left over.
pub const DISPLAY_LEAST: u64 = (ARENA - 0x1f_ffff).div_ceil(2);

/// One display buffer of `w` x `h` (four bytes a pixel) as larp's host lays it out: 64 KiB
/// tiles of 128x128 (larp-gpu `resource.rs` footprint; the same as larp's `backbuffer_budget_for`).
pub fn display_bytes(w: u32, h: u32) -> u64 {
    u64::from(w.div_ceil(128)) * u64::from(h.div_ceil(128)) * 0x10000
}

pub fn fits_arena(w: u32, h: u32) -> bool {
    display_bytes(w, h) <= DISPLAY_MOST
}

/// The output asked for (`VICTORY_WIDE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// The title's own 16:9 modes.
    Title,
    /// The screen's shape at the 4K's tiles when wider than 16:9.
    Screen,
    /// The screen's own size.
    Native,
    /// This size.
    Size(u32, u32),
}

impl Output {
    /// `VICTORY_WIDE`'s value: unset or empty `screen` (the default on core 3), `off` or `0`
    /// the title's.
    pub fn parse(value: Option<&str>) -> Option<Output> {
        let value = value.map(str::trim).unwrap_or("");
        Some(match value.to_ascii_lowercase().as_str() {
            "" | "screen" => Output::Screen,
            "off" | "0" | "title" => Output::Title,
            "native" => Output::Native,
            v => {
                let (w, h) = v.split_once('x')?;
                let (w, h): (u32, u32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
                ((640..=8192).contains(&w) && (360..=4320).contains(&h)).then_some(Output::Size(w, h))?
            }
        })
    }

    /// The title's largest mode for a screen of `sw` x `sh`: `None` keeps its 3840x2160.
    pub fn for_screen(self, (sw, sh): (u32, u32)) -> Option<(u32, u32)> {
        match self {
            Output::Title => None,
            Output::Screen => shaped(sw, sh),
            Output::Native if sw == 0 || sh == 0 => None,
            Output::Native if fits_arena(sw, sh) => Some((sw, sh)),
            Output::Native => budget(sw, sh),
            Output::Size(w, h) => fits_arena(w, h).then_some((w, h)),
        }
    }
}

/// The screen's shape with buffers that fill the block as the 4K ones do (no budget change):
/// 4296x1800 on 3440x1440. Both sides multiples of 24, so two thirds of them (the title's
/// render size) are whole and even. `None` for a screen no wider than 16:9.
pub fn shaped(sw: u32, sh: u32) -> Option<(u32, u32)> {
    if sh == 0 || u64::from(sw) * 9 <= u64::from(sh) * 16 {
        return None;
    }
    let fills = |w: u32, h: u32| (DISPLAY_LEAST..=DISPLAY_MOST).contains(&display_bytes(w, h));
    let aspect = f64::from(sw) / f64::from(sh);
    let mut h = 2160 / 24 * 24;
    while h >= 360 {
        let w = ((f64::from(h) * aspect / 24.0).round() as u32) * 24;
        if w <= 8192 && fills(w, h) {
            return Some((w, h));
        }
        h -= 24;
    }
    None
}

/// The screen's shape at the most the block holds, for a screen with more pixels: the
/// tallest size, both sides multiples of 8.
pub fn budget(sw: u32, sh: u32) -> Option<(u32, u32)> {
    if sw == 0 || sh == 0 {
        return None;
    }
    let aspect = f64::from(sw) / f64::from(sh);
    let mut h = sh.min(4320) / 8 * 8;
    while h >= 360 {
        let w = ((f64::from(h) * aspect / 8.0).round() as u32) * 8;
        if w <= 8192 && fits_arena(w, h) {
            return Some((w, h));
        }
        h -= 8;
    }
    None
}

/// The two back buffers' budget for an output of `w` x `h` with no UI plane: their use
/// rounded up to 2 MiB; `None` where that is the stock 64 MiB.
pub fn budget_for(w: u32, h: u32) -> Option<u32> {
    let use_ = (2 * display_bytes(w, h)).next_multiple_of(0x20_0000);
    if use_ == ARENA { None } else { u32::try_from(use_).ok() }
}

/// The back-buffer block a `w` x `h` output needs: two buffers of it and, with the title's UI
/// plane on, two of 4K, rounded up to 2 MiB (the title breaks with 2 MiB or more left over).
/// 3840x2160 alone is Series X's stock 0x4000000; 1920x1080 with the plane Series S's stock
/// 0x5200000 (larp-game `Capacities::backbuffer_budget`).
pub fn block_for(w: u32, h: u32, ui_plane: bool) -> Option<u32> {
    let plane = if ui_plane { 2 * display_bytes(3840, 2160) } else { 0 };
    u32::try_from((plane + 2 * display_bytes(w, h)).next_multiple_of(0x20_0000)).ok()
}

/// The output this run gives the title (its largest mode, made ours), once [`patch`] has run:
/// `None` where the title keeps its own.
pub fn output() -> Option<(u32, u32)> {
    GIVEN.get().copied().flatten()
}

static GIVEN: OnceLock<Option<(u32, u32)>> = OnceLock::new();

/// The primary screen's mode in its own pixels (larp's process is not DPI aware, so the
/// system metrics would be scaled).
fn screen() -> Option<(u32, u32)> {
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    // SAFETY: a zeroed DEVMODEW with its size set, filled by the call.
    unsafe {
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = size_of::<DEVMODEW>() as u16;
        (EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) != 0)
            .then_some((mode.dmPelsWidth, mode.dmPelsHeight))
    }
}

/// Makes the title's largest mode the one `VICTORY_WIDE` asks for, in its image at `base`
/// (before it runs). Once.
pub fn patch(base: usize) {
    GIVEN.get_or_init(|| {
        let value = std::env::var("VICTORY_WIDE").ok();
        // An output larp is asked for (`LARP_RESOLUTION`) wins over our default.
        if value.is_none()
            && let Some(size) = crate::settings::output_size()
        {
            tracing::info!(?size, "widescreen: LARP_RESOLUTION names the output; VICTORY_WIDE unset: the title's modes kept");
            return None;
        }
        // CGBJ C3DISPLAY: else the settings menu's Display resolution (settings.ini
        // `display_resolution`, read before this).
        let from_file = value.is_none();
        let value = value.or_else(crate::settings::display_choice);
        if from_file && let Some(v) = &value {
            tracing::info!(value = %v, "widescreen: the output from settings.ini display_resolution");
        }
        let Some(asked) = Output::parse(value.as_deref()) else {
            tracing::warn!(value, "widescreen: VICTORY_WIDE is screen, native, off or WIDTHxHEIGHT; the title's modes kept");
            return None;
        };
        let screen = screen().unwrap_or_default();
        let (w, h) = asked.for_screen(screen)?;
        match largest_mode(base, w, h) {
            Ok(()) => {
                tracing::info!(width = w, height = h, ?asked, ?screen, "widescreen: the title's largest mode is ours (VICTORY_WIDE)");
                screen_window(base);
                Some((w, h))
            }
            Err(why) => {
                tracing::warn!(why, "widescreen: the title's modes kept");
                None
            }
        }
    });
}

fn largest_mode(base: usize, w: u32, h: u32) -> Result<(), &'static str> {
    if TABLE + size_of::<[[u32; 4]; 5]>() > crate::gametime::image_size(base) {
        return Err("the title's image is smaller than the retail build's");
    }
    let bytes = |m: &[[u32; 4]]| m.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut ours = MODES;
    ours[4] = [w, h, 60, 1];
    // SAFETY: the title's read-only data, compared first; the title has not started.
    unsafe { larp_loader::patch(base + TABLE, &bytes(&MODES), &bytes(&ours)) }
        .map_err(|_| "the title's mode table is not the retail build's")
}

/// The instruction that gives the title's 2D screen viewports their size (image+0x58048d0
/// sets their window; `vmovsd xmm1, [rip+disp]` of the graphics record's UI size, +0x134 of
/// image+0xa9437b8). Its displacement is moved to the record's current resolution (+0x114),
/// which the device-reset callbacks update to the mode taken.
const WINDOW_LOAD: usize = 0x580_48d4;
const WINDOW_LOAD_OP: [u8; 4] = [0xc5, 0xfb, 0x10, 0x0d];
const UI_SIZE: usize = 0xa94_38ec;
const RESOLUTION: usize = 0xa94_38cc;

/// The instruction at `WINDOW_LOAD` reading `target`.
pub(crate) fn window_load(target: usize) -> [u8; 8] {
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&WINDOW_LOAD_OP);
    bytes[4..].copy_from_slice(&((target as i64 - (WINDOW_LOAD + 8) as i64) as i32).to_le_bytes());
    bytes
}

fn screen_window(base: usize) {
    // SAFETY: the title's code, compared first; the title has not started.
    match unsafe { larp_loader::patch(base + WINDOW_LOAD, &window_load(UI_SIZE), &window_load(RESOLUTION)) } {
        Ok(()) => tracing::info!("widescreen: the front end's screen viewports follow the current resolution"),
        Err(e) => tracing::warn!(error = %e, "widescreen: the screen viewports' size is left as it is"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screens_shape_fills_the_block_as_4k_does() {
        assert_eq!(display_bytes(3840, 2160), 510 * 0x10000);
        assert_eq!(shaped(3440, 1440), Some((4296, 1800)));
        assert_eq!(display_bytes(4296, 1800), display_bytes(3840, 2160));
        for (w, h) in [(3440, 1440), (2560, 1080), (5120, 1440), (3840, 1600)] {
            let (a, b) = shaped(w, h).unwrap();
            assert!((DISPLAY_LEAST..=DISPLAY_MOST).contains(&display_bytes(a, b)), "{w}x{h}: {a}x{b}");
            assert_eq!((a % 24, b % 24), (0, 0));
            let off = (f64::from(a) / f64::from(b)) / (f64::from(w) / f64::from(h)) - 1.0;
            assert!(off.abs() < 0.01, "{w}x{h}: {a}x{b}");
        }
        assert_eq!(shaped(3840, 2160), None);
        assert_eq!(shaped(1920, 1200), None);
    }

    /// larp's own budgets (its `backbuffer_budget_for` comment: 1920x1080 with a 4K UI plane is
    /// 0x5200000) come out of the same tile count; ours have no UI plane.
    #[test]
    fn budgets_are_the_use_of_two_buffers() {
        let with_ui = (2 * display_bytes(3840, 2160) + 2 * display_bytes(1920, 1080)).next_multiple_of(0x20_0000);
        assert_eq!(with_ui, 0x520_0000);
        assert_eq!(budget_for(4296, 1800), None);
        assert_eq!(budget_for(3840, 2160), None);
        // 3440x1440: 27x12 tiles a buffer; under 2 MiB left over.
        let b = budget_for(3440, 1440).unwrap();
        assert_eq!(b, 0x2a0_0000);
        assert!(u64::from(b) - 2 * display_bytes(3440, 1440) < 0x20_0000);
    }

    /// C3CONSOLE: each console's stock block is the use of its own layout, so a Series S run
    /// (stock 0x5200000, 1080p with a 4K UI plane) given 4K or the screen's shape with no
    /// plane needs its budget patched too (run c3cons1 trapped in the title's check).
    #[test]
    fn each_consoles_stock_block_is_its_own_layout() {
        assert_eq!(block_for(3840, 2160, false), Some(0x400_0000), "Series X's stock");
        assert_eq!(block_for(1920, 1080, true), Some(0x520_0000), "Series S's stock");
        assert_eq!(block_for(4296, 1800, false), Some(0x400_0000), "the screen's shape fills X's");
        assert_eq!(block_for(2560, 1440, true), Some(0x5e0_0000));
    }

    #[test]
    fn every_display_choice_is_a_size_the_block_holds() {
        // CGBJ C3DISPLAY: the menu's sizes, as VICTORY_WIDE's words, each fitting the block.
        let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == "display_resolution").unwrap();
        assert!(!def.at_launch(), "in the file and the menu");
        for c in def.choices {
            let out = Output::parse(Some(c.text)).unwrap_or_else(|| panic!("{} is not VICTORY_WIDE's", c.text));
            if let Output::Size(w, h) = out {
                assert!(fits_arena(w, h), "{} does not fit the block", c.text);
                assert_eq!(larp_game::settings::size_of(c.value), (w, h), "{}", c.text);
            }
        }
        assert_eq!(Output::parse(Some("title")), Some(Output::Title));
    }

    #[test]
    fn the_switch_reads_back() {
        assert_eq!(Output::parse(None), Some(Output::Screen));
        assert_eq!(Output::parse(Some("off")), Some(Output::Title));
        assert_eq!(Output::parse(Some("NATIVE")), Some(Output::Native));
        assert_eq!(Output::parse(Some("3440x1440")), Some(Output::Size(3440, 1440)));
        assert_eq!(Output::parse(Some("sideways")), None);
        assert_eq!(Output::Native.for_screen((3440, 1440)), Some((3440, 1440)));
        assert_eq!(Output::Title.for_screen((3440, 1440)), None);
        assert_eq!(Output::Screen.for_screen((2560, 1440)), None);
        // A size the block cannot hold is not given; a bigger screen gets its shape within it.
        assert_eq!(Output::Size(5120, 2160).for_screen((5120, 2160)), None);
        let (w, h) = Output::Native.for_screen((5120, 2160)).unwrap();
        assert!(fits_arena(w, h) && (f64::from(w) / f64::from(h) - 5120.0 / 2160.0).abs() < 0.01, "{w}x{h}");
    }

    /// The bytes of the retail build at image+0x58048d4 read the UI size, and the new
    /// displacement the current resolution, 0x20 before it.
    #[test]
    fn the_screen_window_load_reads_the_current_resolution() {
        assert_eq!(window_load(UI_SIZE), [0xc5, 0xfb, 0x10, 0x0d, 0x10, 0xf0, 0x13, 0x05]);
        assert_eq!(window_load(RESOLUTION), [0xc5, 0xfb, 0x10, 0x0d, 0xf0, 0xef, 0x13, 0x05]);
    }
}
