//! The title's graphics settings the layer offers the player (the
//! settings file and the menu over the game, `larp_hle::settings`):
//! where each lies in the title's settings block, its type, the values
//! offered, and when a change reaches the picture.
//!
//! The block (0x6F8 bytes) is the one `frame_settings_mgr_apply` takes
//! and makes current: a profile part at +0x10 and the system part at
//! +0x450, whose graphics part is at +0x460, its advanced graphics part
//! at +0x4E0 and its video part at +0x628. Offsets here are of the
//! block, as read in the title's code.

/// The size of a settings block.
pub const BLOCK_SIZE: usize = 0x6F8;

/// C3HDR: the graphics part's HDR fields, in the parser's order of
/// `graphics` (its member table at image+0x6c36ab3: `hdr` bool,
/// `hdrIntensity`, `hdrPeakBrightnessUIDefaultNits`,
/// `hdrPeakBrightnessGameDefaultNits` u32, `hdrPeakBrightnessManuallyChanged`
/// bool, `hdrPeakBrightness`, `hdrBlackLevels` u32, `hdrFilmicMode` bool),
/// after the part's table pointer and two version words at +0x460, up to
/// `gamma` at +0x490. The title's menu reads `hdr` at +0x470 (its condition
/// image+0x2243190, cases 0x10-0x12, with "is this output HDR").
pub const HDR_FIELD: usize = 0x470;
/// The HDR fields' offsets and kinds, for the log's check of the layout.
pub const HDR_FIELDS: [(&str, usize, Kind); 9] = [
    ("hdr", 0x470, Kind::Bool),
    ("hdrIntensity", 0x474, Kind::U32),
    ("hdrPeakBrightnessUIDefaultNits", 0x478, Kind::U32),
    ("hdrPeakBrightnessGameDefaultNits", 0x47C, Kind::U32),
    ("hdrPeakBrightnessManuallyChanged", 0x480, Kind::Bool),
    ("hdrPeakBrightness", 0x484, Kind::U32),
    ("hdrBlackLevels", 0x488, Kind::U32),
    ("hdrFilmicMode", 0x48C, Kind::Bool),
    ("gamma", 0x490, Kind::U32),
];

/// How a field is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One byte, 0 or 1.
    Bool,
    U32,
    I32,
    F32,
}

/// What an option sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A field of the title's settings block, at this offset.
    Field { at: usize, kind: Kind },
    /// The render size while an upscaler of ours answers the title's, as
    /// a part of the output size (`apps/larp` `fsr_render_size`).
    UpscalerScale,
    /// The driver's low latency mode (`larp_gpu::reflex`): 0 off, 1 on,
    /// 2 on with boost.
    Reflex,
    /// What answers the title's upscaler (`larp_gpu::dlss`): 0 the
    /// title's own, 1 DLSS, 2 FSR, 3 DLSS Ray Reconstruction.
    Upscaler,
    /// The upscaled picture's sharpening (`larp_gpu::sharpen`): 0 off
    /// to 1.
    Sharpening,
    /// The pictures frame generation makes to each of the title's frames
    /// (`larp_gpu::dlssfg`): 0 none, 1 to 3.
    FrameGeneration,
    /// What generates them (`larp_gpu::dlssfg`): 1 DLSS, 2 FSR, 3 XeSS.
    FrameGenerator,
    /// The levels below the title's choice every streamed texture is asked
    /// for (`larp_gpu::cardmem` `ask_texture_drop`): 0 to 2.
    TextureDetail,
    /// A size, two u32 fields of the title's settings block: the width at
    /// `width_at`, the height at `height_at`. Its choices' values are
    /// [`size`]'s.
    OutputSize { width_at: usize, height_at: usize },
    /// C3DLSS5: DLSS 5 on the finished picture (`larp_gpu::dlss5`): on, and
    /// its controls.
    Dlss5(Dlss5Knob),
    /// C3DISPLAY: the output's size the title is given at its start
    /// (`larp_hle::widescreen`, `VICTORY_WIDE`): read from the file there, by
    /// its choice's text.
    Display,
    /// C3DISPLAY: the picture's window (`larp_gpu::host`
    /// `ask_window_mode`): 0 a window, 1 borderless over its monitor.
    WindowMode,
    /// C3HDR: HDR output (`larp_gpu::hdr`): 0 off, 1 on where the
    /// display is in HDR. The title asks once, at its start.
    Hdr,
    /// C3CONSOLE: the console the title is told it runs on
    /// (`larp_hle::console`): 0 Xbox Series X, 1 Xbox Series S. Read once,
    /// before the title starts (`apps/larp` `run`; `--console` wins).
    Console,
    /// C3NORT: the title's ray tracing (`larp_gpu::nort`): 1 on (the card's RT cores),
    /// 0 off (the replacement set without ray tracing). Read once, before the title starts
    /// (`apps/larp` `run`).
    RayTracing,
    /// C3RAW: what DLSS Ray Reconstruction is given of the title's reflections
    /// (`larp_gpu::rrraw`): 0 as the title's own filters leave them, 1 as their rays found them.
    Reflections,
    /// C3FIDELITY: the black bars of cutscenes and the idle camera (`larp_hle::bars`): 1 as the
    /// title has them, 0 none.
    BlackBars,
    /// C3PT: path tracing for the bounced light (`larp_gpu::pt`): 0 off, 1 contact, 2 full.
    PathTracing,
}

/// C3DLSS5: what a DLSS 5 option sets (`larp_gpu::dlss5::Knob`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dlss5Knob {
    /// 0 off, 1 on.
    On,
    /// 0 to 1.
    Intensity,
    /// 0 to 1.
    Structure,
    /// 0 to 1.
    Tone,
    /// 0, 1 or 2.
    Model,
    /// 0 to 1; -1: no character mask.
    Characters,
}

impl Target {
    /// The text of what the layer does with one of its own options left
    /// at default; `None` for a field of the title's, whose default is the
    /// title's value.
    pub const fn layer_default(self) -> Option<&'static str> {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => None,
            Target::Display => Some("the screen's shape"),
            Target::WindowMode => Some("borderless"),
            Target::Hdr => Some("off"), // C3HDR
            Target::Console => Some("Series X"), // C3CONSOLE
            Target::RayTracing => Some("on"), // C3NORT
            Target::Reflections => Some("raw"), // C3RAW
            Target::BlackBars => Some("on"), // C3FIDELITY
            Target::PathTracing => Some("off"), // C3PT
            Target::Upscaler => Some("DLSS where the card has it, else FSR"),
            Target::UpscalerScale => Some("quality under DLSS with 20 GB of card memory or more, else performance"),
            Target::Sharpening => Some("off"),
            Target::Reflex => Some("on"),
            Target::FrameGeneration => Some("off"),
            Target::FrameGenerator => Some("DLSS where the card has it, else FSR"),
            Target::TextureDetail => Some("full"),
            // C3DLSS5: RTX Remix's defaults.
            Target::Dlss5(k) => Some(match k {
                Dlss5Knob::On => "off",
                Dlss5Knob::Intensity => "1",
                Dlss5Knob::Structure => "0.7",
                Dlss5Knob::Tone => "0.3",
                Dlss5Knob::Model => "A",
                Dlss5Knob::Characters => "0.5",
            }),
        }
    }

    /// Whether it sets fields of the title's settings block (else it is one
    /// of the layer's own options).
    pub const fn in_block(self) -> bool {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => true,
            Target::UpscalerScale
            | Target::Reflex
            | Target::Upscaler
            | Target::Sharpening
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::Dlss5(_) // C3DLSS5: Dlss5
            | Target::Display
            | Target::WindowMode // C3DISPLAY
            | Target::Hdr // C3HDR
            | Target::Console // C3CONSOLE
            | Target::Reflections // C3RAW
            | Target::BlackBars // C3FIDELITY
            | Target::PathTracing // C3PT
            | Target::RayTracing => false, // C3NORT
        }
    }
}

/// A size as one number, a [`Choice`]'s value for [`Target::OutputSize`]:
/// width x 65536 + height. Both sides are below 65536, so the number is
/// below 2^32 and an f64 holds it exactly; [`size_of`] gives the two back.
pub const fn size(width: u32, height: u32) -> f64 {
    (width as u64 * 65536 + height as u64) as f64
}

/// The width and the height of a number made by [`size`].
pub fn size_of(v: f64) -> (u32, u32) {
    let n = v as u64;
    ((n >> 16) as u32, (n & 0xFFFF) as u32)
}

/// When a changed value reaches the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// While it runs: the title does not list the field among those
    /// whose change needs a restart (`frame_settings_needs_restart_cmp`),
    /// and the change goes the way the title's own changes go (its
    /// settings manager's set, then its commit at the manager's update).
    Now,
    /// While it runs, by the title's frame reset: the title lists the
    /// field among those whose change it keeps apart
    /// (`frame_settings_needs_restart_cmp`). Its settings manager's set
    /// puts such a change into its restart-pending block and asks for a
    /// frame reset; at the next frame boundary the render thread commits
    /// the block, gives the alias pool back, runs the 48 callbacks that
    /// make the targets, pools and passes again from the current
    /// settings, and builds the pool anew (the frame reset).
    /// The change goes to the same set as one that takes
    /// effect at once.
    Reset,
    /// At the next start, for the reason given: the field's only reader
    /// runs once. An option declared so is given at the launch alone
    /// ([`Setting::at_launch`]).
    Start(&'static str),
}

/// The page of the menu and the section of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Fields whose effect was read in the title's code, and the layer's
    /// own option.
    Picture,
    /// The title's own quality levels and distances, most of them in the presets ([`crate::presets`]). What some do on
    /// this host was not looked at.
    Quality,
}

/// One value offered: its text in the file and the menu, and the number
/// stored (as the field's kind; for one of the layer's own options, as its
/// [`Target`] says).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub text: &'static str,
    pub value: f64,
}

/// One option: of the file and the menu, or given at the launch alone
/// ([`Setting::at_launch`]).
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// The file's key (ours, not the title's); the option's name in the log.
    pub key: &'static str,
    pub page: Page,
    pub label: &'static str,
    /// What it does, in one line.
    pub about: &'static str,
    pub target: Target,
    pub choices: &'static [Choice],
    pub when: When,
    /// An environment variable that sets the same thing and wins over
    /// the file.
    pub env: Option<&'static str>,
}

impl Setting {
    /// Whether the option is given at the launch alone, by its environment
    /// variable: one the title takes only at its start ([`When::Start`]).
    /// It is in neither the file nor the menu, where a choice would do
    /// nothing until the game is started again; what starts the game names
    /// it.
    pub const fn at_launch(&self) -> bool {
        // C3DISPLAY: the display size is in the file and the menu (Apply and restart);
        // C3HDR: so is HDR; C3CONSOLE: and the console.
        // C3NORT: and ray tracing. C3LAMP: and a field of the title's (`rt_local_shadows`).
        matches!(self.when, When::Start(_))
            && !matches!(
                self.target,
                Target::Display | Target::Hdr | Target::Console | Target::RayTracing | Target::Field { .. }
            )
    }
}

/// C3LIGHT: the options the title reads only in the callbacks of its frame reset, but does not list among those whose change
/// asks for one: the layer asks (`larp_gpu::dlss::ask_reset`). The callback `FUN_143292f80` hands the shadow options
/// to `FUN_145d42ad0`. C3HUNT: `FUN_145b1a6e0` resizes the structure pool on reset (docs/topics/visual-debugging.md
/// "Returning the old structure pool").
pub const READ_AT_RESET: [&str; 3] = ["rt_directional_shadows", "rt_lod_light_shadows", "bvh_quality"];

/// C3MENU3: the headings the menu groups the options under ([`Setting::section`]), in the order it shows them.
pub const SECTIONS: [&str; 16] = [
    "Display",
    "Upscaling",
    "Frame generation and latency",
    "Ray tracing",
    "DLSS 5",
    "Detail",
    "Motion blur",
    "General",
    "Light",
    "Shadows",
    "Reflections",
    "Water",
    "Textures",
    "Texture distance",
    "World",
    "People and vehicles",
];

impl Setting {
    /// C3MENU3: the heading the option stands under in the menu, one of [`SECTIONS`].
    pub fn section(&self) -> &'static str {
        match self.key {
            "display_resolution" | "window_mode" | "hdr" | "resolution" | "frame_rate" | "black_bars" | "gamma" | "sync_interval" => {
                "Display"
            }
            "upscaler" | "upscaler_mode" | "upscaler_sharpening" | "scaling_mode" | "taa" => "Upscaling",
            "frame_generation" | "frame_generator" | "reflex" => "Frame generation and latency",
            "ray_tracing" | "rr_reflections" | "bvh_quality" | "path_tracing" => "Ray tracing",
            k if k.starts_with("rt_") => "Ray tracing",
            k if k.starts_with("dlss5") => "DLSS 5",
            "texture_detail" | "console" => "Detail",
            k if k.starts_with("motion_blur") => "Motion blur",
            "desired_fps" | "graphics_quality_preset" | "async_compute_enabled" | "transfer_queues_enabled" | "sharpen_intensity"
            | "map_msaa" | "vrs_enabled" => "General",
            "global_illumination_quality" | "lighting_quality" | "subsurface_scatter_quality" | "alpha_transmission"
            | "lens_flares_screen_res_div_exponent" | "timecycle_quality" => "Light",
            k if k.starts_with("volumetrics_") => "Light",
            "directional_shadow_quality" | "local_shadow_quality" | "directional_screen_space_shadow_quality"
            | "world_height_shadow_quality" => "Shadows",
            k if k.starts_with("shadow_") => "Shadows",
            "mirror_quality" | "reflection_quality" | "ssro_sample_count" => "Reflections",
            k if k.starts_with("water_") => "Water",
            "texture_quality" | "texture_streaming_quality" | "max_tex_upgrades_per_frame" | "decoration_resolution_shift"
            | "decal_quality" | "pom_quality" | "manual_mip_bias" | "ped_max_texture_quality" | "ped_prop_max_texture_quality"
            | "vehicle_max_texture_quality" | "weapon_max_texture_quality" => "Textures",
            k if k.starts_with("tex_lod_") => "Texture distance",
            "damage_models_enabled" | "fur_display_quality" | "hair_gpu_memory_budget" | "hair_simulation_quality"
            | "vehicle_lod_bias" | "vehicle_hd_count" => "People and vehicles",
            "tessellation" | "deepsurface_quality" | "grass_lod" | "lod_scale" | "small_cull_threshold" | "imposter_quality"
            | "particle_quality" => "World",
            k if k.starts_with("tree_") => "World",
            _ => "Other",
        }
    }
}

/// An option given at the launch alone has a variable to be given by.
const _: () = {
    let mut i = 0;
    while i < SETTINGS.len() {
        assert!(!SETTINGS[i].at_launch() || SETTINGS[i].env.is_some());
        i += 1;
    }
};

const fn c(text: &'static str, value: f64) -> Choice {
    Choice { text, value }
}

const SWITCH: &[Choice] = &[c("off", 0.0), c("on", 1.0)];
/// C3DLSS5: 0 to 1 in tenths.
const TENTHS: &[Choice] = &[
    c("0", 0.0),
    c("0.1", 0.1),
    c("0.2", 0.2),
    c("0.3", 0.3),
    c("0.4", 0.4),
    c("0.5", 0.5),
    c("0.6", 0.6),
    c("0.7", 0.7),
    c("0.8", 0.8),
    c("0.9", 0.9),
    c("1", 1.0),
];
/// The title's quality levels (its enum table 0x146D70D18 also has
/// Custom 4 and Special 5, which are not offered).
const QUALITY: &[Choice] = &[c("low", 0.0), c("medium", 1.0), c("high", 2.0), c("ultra", 3.0)];

const fn field(at: usize, kind: Kind) -> Target {
    Target::Field { at, kind }
}

const fn quality(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    at: usize,
    kind: Kind,
    choices: &'static [Choice],
    when: When,
) -> Setting {
    Setting { key, page: Page::Quality, label, about, target: field(at, kind), choices, when, env: None }
}

/// Every option: those of the file and the menu in their order there, and
/// the one given at the launch alone. Left out of the
/// title's graphics, advanced graphics and video parts: what the layer's
/// presentation decides on this host (adapter and output, the other
/// resolutions, refresh rate, the window, triple buffering) and the HDR
/// fields (C3HDR: the layer's own `hdr` decides HDR and puts the
/// title's `hdr` field, [`HDR_FIELD`], on with it).
pub const SETTINGS: &[Setting] = &[
    // C3DISPLAY (the user, 2026-12-06: "set the render resolution and the display
    // resolution (option for all widescreen resos) + borderless full screen").
    Setting {
        key: "display_resolution",
        page: Page::Picture,
        label: "Display resolution",
        about: "The output's size: the screen's shape (4296x1800 on a 3440x1440 screen), the screen's own size, the title's 16:9 sizes, or a size; the window or screen shows it scaled. Sizes whose two display buffers fit the title's 64 MiB block.",
        target: Target::Display,
        choices: &[
            c("screen", 0.0),
            c("native", 1.0),
            c("title", 2.0),
            c("1920x1080", size(1920, 1080)),
            c("2560x1440", size(2560, 1440)),
            c("3200x1800", size(3200, 1800)),
            c("3840x2160", size(3840, 2160)),
            c("1920x1200", size(1920, 1200)),
            c("2560x1600", size(2560, 1600)),
            c("2560x1080", size(2560, 1080)),
            c("3440x1440", size(3440, 1440)),
            c("3840x1600", size(3840, 1600)),
            c("4296x1800", size(4296, 1800)),
            c("3840x1080", size(3840, 1080)),
            c("5120x1440", size(5120, 1440)),
        ],
        when: When::Start("the title makes its back buffers once, at start: Apply and restart"),
        env: Some("VICTORY_WIDE"),
    },
    Setting {
        key: "window_mode",
        page: Page::Picture,
        label: "Window mode",
        about: "Borderless: the window covers its monitor without a frame, the picture scaled to it. Windowed: a window with a frame. Alt+Enter switches between them too.",
        target: Target::WindowMode,
        choices: &[c("borderless", 1.0), c("windowed", 0.0)],
        when: When::Now,
        env: Some("LARP_WINDOW_MODE"),
    },
    // C3HDR (the user, 2026-12-07: "add HDR support and to f10 menu, default off").
    Setting {
        key: "hdr",
        page: Page::Picture,
        label: "HDR",
        about: "HDR10 output: the title is told its display is in HDR and renders and presents HDR10 (PQ, BT.2020), as on a console on an HDR TV. Needs Windows' HDR on for the screen; off, or without it, the picture is SDR as before.",
        target: Target::Hdr,
        choices: SWITCH,
        when: When::Start("the title asks the display for HDR once, at its start: Apply and restart"),
        env: Some("LARP_HDR"),
    },
    // C3CONSOLE (the user, 2026-12-08: "add an option in f10 menu to select XBOX Series X or
    // S profile").
    Setting {
        key: "console",
        page: Page::Picture,
        label: "Console profile",
        about: "The Xbox the title is told it runs on: Series X (its full picture), or Series S (the title's own lower resolution, settings and memory for the smaller console).",
        target: Target::Console,
        choices: &[c("series-x", 0.0), c("series-s", 1.0)],
        when: When::Start("the title reads the console it runs on once, at its start: Apply and restart"),
        env: Some("LARP_CONSOLE"),
    },
    // C3NORT (the user, 2026-12-09: "add an option to F10 menu to turn off ray tracing ...
    // replace all raytracing (toggleable in settings menu) with replacement shaders").
    Setting {
        key: "ray_tracing",
        page: Page::Picture,
        label: "Ray tracing",
        about: "On: the title's ray-traced shadows, indirect light and reflections, on the card's RT cores (cards with DirectX ray tracing tier 1.1). Off: no ray tracing; the programs that trace rays run as replacement shaders that trace none (shadow maps, screen-space tracing), for cards without RT cores.",
        target: Target::RayTracing,
        choices: SWITCH,
        when: When::Start("the ray-tracing structures and the programs' pipelines are chosen once, at start: Apply and restart"),
        env: Some("LARP_RAY_TRACING"),
    },
    Setting {
        key: "resolution",
        page: Page::Picture,
        label: "Resolution",
        about: "Output size the title renders at: its window, its back buffers and the targets sized from the output (the render size is a part of it).",
        // video.resolutionFullscreen: frame_settings_fill_device_cfg copies
        // it into the device config and takes the mode of that size from
        // the title's own fixed list (these five sizes; one not in it
        // becomes a listed one there, while the frame resets take the
        // setting as it is). rdev_init makes the window and the back
        // buffers at the config's size, once; nothing makes the back
        // buffers again for a changed size.
        target: Target::OutputSize { width_at: 0x654, height_at: 0x658 },
        choices: &[
            c("3840x2160", size(3840, 2160)),
            c("2560x1440", size(2560, 1440)),
            c("1920x1080", size(1920, 1080)),
            c("1664x936", size(1664, 936)),
            c("1280x720", size(1280, 720)),
        ],
        when: When::Start("the title makes its window and back buffers at this size once, at start"),
        env: Some("LARP_RESOLUTION"),
    },
    Setting {
        key: "frame_rate",
        page: Page::Picture,
        label: "Frame-rate cap",
        about: "Frames a second the title aims for: the frame interval it asks for and the least step of its game clock.",
        // video.frameRateLimit: frame_settings_apply_display_q makes the
        // target interval and the game timer's least step from it at
        // every apply.
        target: field(0x660, Kind::U32),
        choices: &[c("30", 30.0), c("40", 40.0), c("60", 60.0)],
        when: When::Now,
        env: Some("LARP_FRAME_RATE"),
    },
    Setting {
        key: "upscaler",
        page: Page::Picture,
        label: "Upscaler",
        about: "What upscales the picture: NVIDIA DLSS, or AMD FSR (FSR 4 on the AMD cards that have it, else FSR 3.1), in place of the title's own, which renders at two thirds of the output size (off; frame generation brings DLSS, else FSR, while it is on). \
                DLSS RR is DLSS with Ray Reconstruction, which also cleans and sharpens the ray-traced reflections and light, for about 2 ms more of the card a frame.",
        target: Target::Upscaler,
        // C3RR: "dlss rr".
        choices: &[c("off", 0.0), c("dlss", 1.0), c("dlss rr", 3.0), c("fsr", 2.0)],
        when: When::Reset,
        env: Some("LARP_UPSCALER"),
    },
    // C3RAW.
    Setting {
        key: "rr_reflections",
        page: Page::Picture,
        label: "Reflections (DLSS RR)",
        about: "What DLSS Ray Reconstruction is given of the ray-traced reflections, water and glass. Raw: reflections and glass as the rays found them, at the picture's full render size; Ray Reconstruction alone cleans them. Water keeps the title's own smoothing over neighbouring pixels, or lamps on it flicker. Filtered: the title's own smoothing first, for all of them. Nothing changes with another upscaler.",
        target: Target::Reflections,
        choices: &[c("filtered", 0.0), c("raw", 1.0)],
        when: When::Reset,
        env: Some("LARP_RR_REFLECTIONS"),
    },
    Setting {
        key: "upscaler_mode",
        page: Page::Picture,
        label: "Render resolution (upscaler)",
        about: "Render size while DLSS or FSR upscales, each side as a part of the output's: native 1 (every pixel rendered: NVIDIA's DLAA, or FSR's Native AA), 0.75 (about 1080 lines on a 1440 output: 2576x1088 at 3440x1440), quality 0.667, balanced 0.58, performance 0.5, ultra performance 0.333, to the nearest multiple of 16 pixels.",
        target: Target::UpscalerScale,
        choices: &[
            // C3DISPLAY: the output's size, DLSS's DLAA (`larp_gpu::dlss` perf_quality).
            c("native", 1.0),
            // C3DISPLAY (the user, 2026-12-06: "a 21:9 resolution similar to 1920x1080",
            // upscaled to 3440x1440): DLSS's quality model at this ratio.
            c("0.75", 0.75),
            c("quality", 2.0 / 3.0),
            c("balanced", 0.58),
            c("performance", 0.5),
            c("ultra performance", 1.0 / 3.0),
        ],
        when: When::Reset,
        env: Some("LARP_UPSCALER_SCALE"),
    },
    Setting {
        key: "upscaler_sharpening",
        page: Page::Picture,
        label: "Upscaler sharpening",
        about: "Sharpening of the upscaled picture: FSR's own under FSR, AMD's RCAS under DLSS, none with the title's own upscaler. The title's own sharpening never runs with an upscaler.",
        target: Target::Sharpening,
        choices: &[
            c("off", 0.0),
            c("0.1", 0.1),
            c("0.2", 0.2),
            c("0.3", 0.3),
            c("0.4", 0.4),
            c("0.5", 0.5),
            c("0.6", 0.6),
            c("0.7", 0.7),
            c("0.8", 0.8),
            c("0.9", 0.9),
            c("1", 1.0),
        ],
        when: When::Now,
        env: Some("LARP_SHARPENING"),
    },
    // C3DLSS5: DLSS 5 and its controls (`larp_gpu::dlss5`).
    Setting {
        key: "dlss5",
        page: Page::Picture,
        label: "DLSS 5 (neural rendering)",
        about: "NVIDIA's neural rendering on the finished picture, before the interface: lighting and materials made again by NVIDIA's model. RTX 50 cards, DLSS as the upscaler, its runtime in LARP_DLSS5_PATH. Costs card time.",
        target: Target::Dlss5(Dlss5Knob::On),
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_DLSS5"),
    },
    Setting {
        key: "dlss5_intensity",
        page: Page::Picture,
        label: "DLSS 5 intensity",
        about: "How much of DLSS 5's picture is shown, 0 (none) to 1 (all).",
        target: Target::Dlss5(Dlss5Knob::Intensity),
        choices: TENTHS,
        when: When::Now,
        env: Some("LARP_DLSS5_INTENSITY"),
    },
    Setting {
        key: "dlss5_structure",
        page: Page::Picture,
        label: "DLSS 5 structure",
        about: "How far DLSS 5 changes detail, shadows and materials: 0 keeps the title's, 1 the most.",
        target: Target::Dlss5(Dlss5Knob::Structure),
        choices: TENTHS,
        when: When::Now,
        env: Some("LARP_DLSS5_STRUCTURE"),
    },
    Setting {
        key: "dlss5_tone",
        page: Page::Picture,
        label: "DLSS 5 tone",
        about: "How far DLSS 5 changes lightness, darkness and colour: 0 keeps the title's, 1 the most.",
        target: Target::Dlss5(Dlss5Knob::Tone),
        choices: TENTHS,
        when: When::Now,
        env: Some("LARP_DLSS5_TONE"),
    },
    Setting {
        key: "dlss5_model",
        page: Page::Picture,
        label: "DLSS 5 model",
        about: "Which of NVIDIA's three DLSS 5 models: their looks differ by scene.",
        target: Target::Dlss5(Dlss5Knob::Model),
        choices: &[c("A", 0.0), c("B", 1.0), c("C", 2.0)],
        when: When::Now,
        env: Some("LARP_DLSS5_MODEL"),
    },
    Setting {
        key: "dlss5_characters",
        page: Page::Picture,
        label: "DLSS 5 on characters",
        about: "How far DLSS 5 changes the people its own mask finds, 0 (not at all) to 1; off: no such mask, people are changed as the rest.",
        target: Target::Dlss5(Dlss5Knob::Characters),
        choices: &[
            c("off", -1.0),
            c("0", 0.0),
            c("0.1", 0.1),
            c("0.2", 0.2),
            c("0.3", 0.3),
            c("0.4", 0.4),
            c("0.5", 0.5),
            c("0.6", 0.6),
            c("0.7", 0.7),
            c("0.8", 0.8),
            c("0.9", 0.9),
            c("1", 1.0),
        ],
        when: When::Now,
        env: Some("LARP_DLSS5_CHARACTERS"),
    },
    Setting {
        key: "frame_generation",
        page: Page::Picture,
        label: "Frame generation",
        about: "Pictures generated between the title's frames: one, two or three to each (2x to 4x). FSR makes one, and so does XeSS on cards not Intel's. With the upscaler off, DLSS (else FSR) upscales while it is on, at the upscaler's render resolution: the title's own upscaler gives it no depth or motion vectors.",
        target: Target::FrameGeneration,
        choices: &[c("off", 0.0), c("2x", 1.0), c("3x", 2.0), c("4x", 3.0)],
        when: When::Now,
        env: Some("LARP_FRAME_GENERATION"),
    },
    Setting {
        key: "frame_generator",
        page: Page::Picture,
        label: "Frame generator",
        about: "What generates the pictures between the title's frames: NVIDIA DLSS frame generation (through NVIDIA Streamline, which shows and paces them; RTX 40 and 50 cards), AMD FSR's (any card; shown by the layer) or Intel XeSS's (any card, 2x on those not Intel's; shows and paces them itself, with Intel's XeLL in Reflex's place). Each works with either upscaler.",
        target: Target::FrameGenerator,
        choices: &[c("dlss", 1.0), c("fsr", 2.0), c("xess", 3.0)],
        when: When::Now,
        env: Some("LARP_FRAME_GENERATOR"),
    },
    Setting {
        key: "reflex",
        page: Page::Picture,
        label: "NVIDIA Reflex",
        about: "The driver starts each frame's game tick as late as the card can take the frame, so what the pad does shows sooner. Boost also holds the card at its highest clock. NVIDIA cards.",
        target: Target::Reflex,
        choices: &[c("off", 0.0), c("on", 1.0), c("boost", 2.0)],
        when: When::Now,
        env: Some("LARP_REFLEX"),
    },
    Setting {
        key: "texture_detail",
        page: Page::Picture,
        label: "Texture detail",
        about: "Streamed textures one or two levels coarser than the title asks for, at every distance: each level down takes about three quarters off the nearest textures' memory on the card. For a card whose memory fills (VRAM in the full stats, F3).",
        target: Target::TextureDetail,
        choices: &[c("full", 0.0), c("1 level down", 1.0), c("2 levels down", 2.0)],
        when: When::Now,
        env: Some("LARP_TEXTURE_DETAIL"),
    },
    Setting {
        key: "scaling_mode",
        page: Page::Picture,
        label: "Render scale (title's)",
        about: "The title's own render size as a part of the output size; while DLSS or FSR upscales its size is used instead.",
        // advancedGraphics.scalingMode: frame_render_ratio_by_mode_q.
        target: field(0x594, Kind::I32),
        choices: &[
            c("1/1", 0.0),
            c("1/2", 1.0),
            c("2/3", 2.0),
            c("3/4", 3.0),
            c("4/5", 4.0),
            c("5/6", 5.0),
            c("7/8", 6.0),
            c("9/10", 7.0),
            c("11/12", 8.0),
            c("14/15", 9.0),
            c("29/30", 10.0),
        ],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "taa",
        page: Page::Picture,
        label: "Temporal anti-aliasing",
        about: "The title's temporal anti-aliasing: 0 turns it off, above 0 on (1 is the title's default).",
        // graphics.taa: frame_settings_apply_sharpen_taa_fsr (> 0, == 1).
        target: field(0x4CC, Kind::I32),
        choices: &[c("0", 0.0), c("1", 1.0), c("2", 2.0)],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur",
        page: Page::Picture,
        label: "Motion blur",
        about: "The title's motion blur.",
        // advancedGraphics.motionBlur: frame_settings_apply_motion_blur.
        target: field(0x56C, Kind::Bool),
        choices: SWITCH,
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur_limit",
        page: Page::Picture,
        label: "Motion blur limit",
        about: "Longest blur, the limit of the motion blur's length (the title's default is 16).",
        // advancedGraphics.motionBlurLimit: read every frame by
        // frame_settings_apply_motion_blur.
        target: field(0x570, Kind::F32),
        choices: &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "motion_blur_scale",
        page: Page::Picture,
        label: "Motion blur scale",
        about: "Strength of the motion blur, a factor on its length (the title's default is 1).",
        target: field(0x574, Kind::F32),
        choices: &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0)],
        when: When::Now,
        env: None,
    },
    // C3FIDELITY.
    Setting {
        key: "black_bars",
        page: Page::Picture,
        label: "Black bars in cutscenes",
        about: "The title's black bars around the picture in cutscenes and on the idle camera. Off: the scene fills the screen, and what its makers kept just out of sight can show. The intro's title cards are a film and keep theirs.",
        target: Target::BlackBars,
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_BLACK_BARS"),
    },
    Setting {
        key: "gamma",
        page: Page::Picture,
        label: "Gamma",
        about: "The picture's gamma, 2.4 at the title's default of 15 (gamma x 0.0533 + 1.6).",
        // graphics.gamma: frame_render_settings_init_q at the renderer's
        // start, and frame_settings_listener_gamma_q, a listener of the
        // settings manager's, at every apply that changes it.
        target: field(0x490, Kind::U32),
        choices: &[
            c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("5", 5.0), c("6", 6.0), c("7", 7.0),
            c("8", 8.0), c("9", 9.0), c("10", 10.0), c("11", 11.0), c("12", 12.0), c("13", 13.0), c("14", 14.0),
            c("15", 15.0), c("16", 16.0), c("17", 17.0), c("18", 18.0), c("19", 19.0), c("20", 20.0), c("21", 21.0),
            c("22", 22.0), c("23", 23.0), c("24", 24.0), c("25", 25.0), c("26", 26.0), c("27", 27.0), c("28", 28.0),
            c("29", 29.0), c("30", 30.0),
        ],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "sync_interval",
        page: Page::Picture,
        label: "Sync interval",
        about: "Display refreshes a frame; it sets the frame rate only while the frame-rate cap is 0.",
        // video.vSync: frame_settings_target_fps.
        target: field(0x664, Kind::U32),
        choices: &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)],
        when: When::Reset,
        env: None,
    },
    quality("desired_fps", "Desired frame rate", "A frame rate the title keeps beside the cap; no reader of it was found.", 0x49c, Kind::U32, &[c("30", 30.0), c("40", 40.0), c("60", 60.0)], When::Now),
    quality("directional_shadow_quality", "Sun shadow quality", "Quality of the sun's shadows.", 0x4a0, Kind::I32, QUALITY, When::Reset),
    // C3NIGHT: our own default (`larp-hle` `settings.rs` `ours`).
    quality("global_illumination_quality", "Global illumination quality", "Bounced light: how finely it is gathered. Default: medium, the console's own. Ultra puts speckle and hot spots on lit walls and smears shaded posts.", 0x4a8, Kind::I32, QUALITY, When::Reset),
    quality("graphics_quality_preset", "Graphics quality preset", "The title's graphics preset number; no reader of it was found.", 0x4ac, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    quality("lighting_quality", "Lighting quality", "Quality of the lighting.", 0x4b4, Kind::I32, QUALITY, When::Now),
    quality("local_shadow_quality", "Local shadow quality", "Quality of the shadows of local lights.", 0x4b8, Kind::I32, QUALITY, When::Reset),
    quality("mirror_quality", "Mirror quality", "Quality of mirror reflections.", 0x4bc, Kind::I32, QUALITY, When::Reset),
    quality("particle_quality", "Particle quality", "Quality of particles.", 0x4c0, Kind::I32, QUALITY, When::Now),
    quality("reflection_quality", "Reflection quality", "Quality of reflections.", 0x4c4, Kind::I32, QUALITY, When::Reset),
    quality("subsurface_scatter_quality", "Subsurface scattering", "Quality of subsurface scattering (skin and the like).", 0x4c8, Kind::I32, QUALITY, When::Reset),
    quality("tessellation", "Tessellation", "Tessellation level.", 0x4d0, Kind::I32, QUALITY, When::Now),
    quality("texture_quality", "Texture quality", "Texture quality; no reader of it was found.", 0x4d4, Kind::I32, QUALITY, When::Now),
    quality("volumetrics_quality", "Volumetrics quality", "Quality of volumetric effects (fog, light shafts).", 0x4d8, Kind::I32, QUALITY, When::Now),
    quality("water_quality", "Water quality", "Quality of water.", 0x4dc, Kind::I32, QUALITY, When::Now),
    quality("async_compute_enabled", "Asynchronous compute", "Lets the title run work on its asynchronous compute queue.", 0x4f0, Kind::Bool, SWITCH, When::Now),
    quality("alpha_transmission", "Light through thin surfaces", "Quality of light through thin surfaces (leaves, cloth).", 0x4f4, Kind::I32, QUALITY, When::Now),
    // C3PT (after Tequila, by thefrizzynero and recompdev; docs/topics/path-tracing.md).
    Setting {
        key: "path_tracing",
        page: Page::Quality,
        label: "Path tracing",
        about: "Rays of our own for the bounced light, besides the title's. Contact: two rays a pixel, up to 8 m, darken it where things meet and bring the light of what stands close by, the sun's too. Full: long rays in place of the title's light, with the colour, the sun and the lamps of what they strike; costs the most. Off: the title's light alone. Needs ray tracing.",
        target: Target::PathTracing,
        choices: &[c("off", 0.0), c("contact", 1.0), c("full", 2.0)],
        when: When::Now,
        env: Some("LARP_PATH_TRACING"),
    },
    quality("bvh_quality", "Ray-tracing structure quality", "Quality of the ray-tracing structures.", 0x4f8, Kind::I32, QUALITY, When::Reset),
    quality("damage_models_enabled", "Damage models", "Damage models of vehicles and objects.", 0x4fc, Kind::Bool, SWITCH, When::Now),
    quality("decal_quality", "Decal quality", "Quality of decals.", 0x500, Kind::I32, QUALITY, When::Now),
    quality("decoration_resolution_shift", "Decoration texture shift", "Resolution of decoration textures, as a power-of-two shift down.", 0x504, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Reset),
    quality("deepsurface_quality", "Deep surface quality", "Quality of deep surfaces (snow, mud, sand that deforms).", 0x508, Kind::I32, QUALITY, When::Reset),
    quality("directional_screen_space_shadow_quality", "Sun screen-space shadows", "Quality of the sun's screen-space shadows.", 0x50c, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    quality("fur_display_quality", "Fur display quality", "Quality of fur.", 0x514, Kind::I32, QUALITY, When::Now),
    quality("grass_lod", "Grass detail distance", "Distance scale of grass detail.", 0x518, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("0.8", 0.8), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("hair_gpu_memory_budget", "Hair memory budget", "Memory budget of hair on the card.", 0x51c, Kind::I32, QUALITY, When::Now),
    quality("hair_simulation_quality", "Hair simulation quality", "Quality of the hair simulation.", 0x520, Kind::I32, QUALITY, When::Now),
    quality("lod_scale", "Object detail distance", "Distance scale of object detail. Default here: 2; 1 is the title's own.", 0x524, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("tex_lod_scale_global", "Texture distance, all", "Texture detail distance scale, all textures.", 0x528, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("tex_lod_scale_mat_high", "Texture distance, high mat.", "Texture detail distance scale, high-detail materials.", 0x52c, Kind::F32, &[c("0.0625", 0.0625), c("0.125", 0.125), c("0.1875", 0.1875), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("1", 1.0)], When::Now),
    quality("tex_lod_scale_mat_med", "Texture distance, medium mat.", "Texture detail distance scale, medium-detail materials.", 0x530, Kind::F32, &[c("0.125", 0.125), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("2", 2.0)], When::Now),
    quality("tex_lod_scale_mat_low", "Texture distance, low mat.", "Texture detail distance scale, low-detail materials.", 0x534, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("tex_lod_scale_buildings", "Texture distance, buildings", "Texture detail distance scale, buildings.", 0x538, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("tex_lod_scale_objects", "Texture distance, objects", "Texture detail distance scale, objects.", 0x53c, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("tex_lod_scale_hd", "Texture distance, HD models", "Texture detail distance scale, high-detail models.", 0x540, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("tex_lod_scale_orphan_hd", "Texture distance, lone HD", "Texture detail distance scale, high-detail models without a parent.", 0x544, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("tex_lod_scale_lod", "Texture distance, distant", "Texture detail distance scale, distant models.", 0x548, Kind::F32, &[c("0.5", 0.5), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("8", 8.0)], When::Now),
    quality("tex_lod_scale_slod1", "Texture distance, far 1", "Texture detail distance scale, far models, level 1.", 0x54c, Kind::F32, &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("16", 16.0)], When::Now),
    quality("tex_lod_scale_slod2", "Texture distance, far 2", "Texture detail distance scale, far models, level 2.", 0x550, Kind::F32, &[c("2", 2.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("32", 32.0)], When::Now),
    quality("tex_lod_scale_slod3", "Texture distance, far 3", "Texture detail distance scale, far models, level 3.", 0x554, Kind::F32, &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("64", 64.0)], When::Now),
    quality("tex_lod_scale_slod4", "Texture distance, far 4", "Texture detail distance scale, far models, level 4.", 0x558, Kind::F32, &[c("8", 8.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("48", 48.0), c("64", 64.0), c("128", 128.0)], When::Now),
    quality("small_cull_threshold", "Small object cull size", "Size under which small objects are not drawn.", 0x55c, Kind::F32, &[c("0", 0.0), c("0.5", 0.5), c("1", 1.0), c("2", 2.0), c("4", 4.0)], When::Now),
    quality("max_tex_upgrades_per_frame", "Texture upgrades a frame", "Texture detail upgrades the streamer makes a frame at most.", 0x560, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("5", 5.0), c("10", 10.0), c("20", 20.0), c("40", 40.0)], When::Now),
    quality("texture_streaming_quality", "Texture streaming quality", "Quality of texture streaming.", 0x564, Kind::I32, QUALITY, When::Now),
    quality("lens_flares_screen_res_div_exponent", "Lens flare resolution shift", "Resolution of lens flares, as a power-of-two division of the screen.", 0x568, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)], When::Now),
    quality("ped_max_texture_quality", "People texture limit", "Highest texture quality of people.", 0x57c, Kind::I32, QUALITY, When::Now),
    quality("ped_prop_max_texture_quality", "People props texture limit", "Highest texture quality of people's props.", 0x580, Kind::I32, QUALITY, When::Now),
    quality("pom_quality", "Parallax occlusion quality", "Quality of parallax occlusion mapping.", 0x584, Kind::I32, QUALITY, When::Now),
    quality("rt_directional_shadows", "Ray-traced sun shadows", "Ray-traced shadows of the sun, also near the camera: straight edges. Default here: high, as on the PS5 Pro; low is the Xbox's own, drawn near by.", 0x588, Kind::I32, QUALITY, When::Reset),
    quality("rt_local_shadows", "Ray-traced local shadows", "Ray-traced shadows of local lights (lamps), people's hair in them. Default here: high, as on the PS5 Pro; low is the Xbox's own, drawn and without hair, and spares the card some time.", 0x58c, Kind::I32, QUALITY, When::Start("the title sets up its lamps' ray-traced shadows once, at its start: Apply and restart")),
    quality("rt_lod_light_shadows", "Ray-traced distant lights", "Ray-traced shadows of distant lights.", 0x590, Kind::Bool, SWITCH, When::Reset),
    quality("rt_dynamic_shadows", "Ray-traced moving shadows", "Ray-traced shadows of moving objects.", 0x591, Kind::Bool, SWITCH, When::Now),
    quality("shadow_alpha_shadow_quality", "See-through shadow quality", "Quality of shadows of see-through surfaces.", 0x59c, Kind::I32, QUALITY, When::Now),
    quality("shadow_alpha_tinted_shadows", "Tinted see-through shadows", "Tinted shadows of see-through surfaces.", 0x5a0, Kind::Bool, SWITCH, When::Now),
    quality("shadow_grass_shadows", "Grass shadows", "Quality of grass shadows.", 0x5a4, Kind::I32, QUALITY, When::Now),
    quality("shadow_long_shadows", "Long shadows", "Long shadows.", 0x5a8, Kind::Bool, SWITCH, When::Now),
    quality("shadow_particle_shadows", "Particle shadows", "Shadows of particles.", 0x5a9, Kind::Bool, SWITCH, When::Now),
    quality("shadow_soft_shadows", "Soft shadows", "Soft shadows.", 0x5ac, Kind::I32, QUALITY, When::Reset),
    quality("sharpen_intensity", "Sharpening strength (adv.)", "A second sharpening strength, of the advanced part; no reader of it was found.", 0x5b4, Kind::F32, &[c("0", 0.0), c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.25", 1.25), c("1.5", 1.5), c("2", 2.0)], When::Now),
    quality("ssro_sample_count", "Screen-space samples", "Samples of the screen-space reflection and occlusion.", 0x5b8, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("4", 4.0), c("8", 8.0)], When::Now),
    quality("transfer_queues_enabled", "Transfer queues", "Lets the title use its transfer queues.", 0x5c4, Kind::Bool, SWITCH, When::Now),
    quality("tree_quality", "Tree quality", "Quality of trees.", 0x5c8, Kind::I32, QUALITY, When::Now),
    quality("tree_tessellation_enabled", "Tree tessellation", "Tessellation of trees.", 0x5cc, Kind::Bool, SWITCH, When::Now),
    quality("imposter_quality", "Imposter quality", "Quality of imposters (flat stand-ins for distant objects).", 0x5d0, Kind::I32, QUALITY, When::Now),
    quality("vehicle_lod_bias", "Vehicle detail bias", "Detail bias of vehicles.", 0x5d4, Kind::F32, &[c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
    quality("vehicle_max_texture_quality", "Vehicle texture limit", "Highest texture quality of vehicles.", 0x5d8, Kind::I32, QUALITY, When::Now),
    quality("vehicle_hd_count", "High-detail vehicles", "Vehicles in high detail at once.", 0x5dc, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0)], When::Now),
    quality("volumetrics_lighting_quality", "Volumetric lighting quality", "Quality of the lighting of volumetric effects.", 0x5e0, Kind::I32, QUALITY, When::Reset),
    quality("volumetrics_raymarch_resolution_unclamped", "Volumetric full resolution", "Ray marching of volumetric effects at an unclamped resolution.", 0x5e8, Kind::Bool, SWITCH, When::Reset),
    quality("water_lighting_quality", "Water lighting quality", "Quality of the lighting of water.", 0x5ec, Kind::I32, QUALITY, When::Reset),
    quality("water_reflection_res_x", "Water reflection width", "Width of the water reflection.", 0x5f0, Kind::I32, &[c("256", 256.0), c("512", 512.0), c("1024", 1024.0), c("2048", 2048.0)], When::Now),
    quality("water_reflection_res_y", "Water reflection height", "Height of the water reflection.", 0x5f4, Kind::I32, &[c("128", 128.0), c("256", 256.0), c("512", 512.0), c("1024", 1024.0)], When::Now),
    quality("water_reflection_ssr", "Water screen-space reflection", "Screen-space reflections on water.", 0x5f8, Kind::Bool, SWITCH, When::Now),
    quality("water_simulation_quality", "Water simulation quality", "Quality of the water simulation.", 0x604, Kind::I32, QUALITY, When::Reset),
    quality("water_surface_wave_sim_quality", "Water wave simulation", "Quality of the water surface wave simulation.", 0x608, Kind::I32, QUALITY, When::Now),
    quality("water_tessellation_quality", "Water tessellation", "Tessellation of water.", 0x60c, Kind::I32, QUALITY, When::Now),
    quality("weapon_max_texture_quality", "Weapon texture limit", "Highest texture quality of weapons.", 0x610, Kind::I32, QUALITY, When::Now),
    quality("world_height_shadow_quality", "Height-map shadow quality", "Quality of the world height-map shadows.", 0x614, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    quality("map_msaa", "Map multisampling", "Multisampling of the map.", 0x618, Kind::Bool, SWITCH, When::Now),
    quality("vrs_enabled", "Variable-rate shading", "Variable-rate shading.", 0x619, Kind::Bool, SWITCH, When::Now),
    quality("timecycle_quality", "Time-of-day quality", "Quality of the time-of-day effects.", 0x61c, Kind::I32, QUALITY, When::Now),
    quality("manual_mip_bias", "Texture level bias", "Texture level bias added by hand (below 0 sharper, above 0 blurrier).", 0x620, Kind::F32, &[c("-2", -2.0), c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// C3MENU3: every option stands under a heading the menu shows.
    #[test]
    fn every_option_has_a_heading() {
        for s in SETTINGS {
            assert!(SECTIONS.contains(&s.section()), "{}: {}", s.key, s.section());
        }
        let of = |key: &str| SETTINGS.iter().find(|s| s.key == key).unwrap().section();
        assert_eq!((of("rt_local_shadows"), of("shadow_soft_shadows"), of("texture_detail")), ("Ray tracing", "Shadows", "Detail"));
    }

    /// C3LIGHT: what the title reads only at its frame reset is an option of its settings block that waits for one.
    #[test]
    fn what_is_read_at_a_reset_waits_for_it() {
        for key in READ_AT_RESET {
            let s = SETTINGS.iter().find(|s| s.key == key).unwrap();
            assert!(s.target.in_block() && s.when == When::Reset, "{key}");
        }
    }

    /// C3LAMP: the lamps' ray-traced shadows are offered at every level of the title's, for the next start (three
    /// bytes the title sets once from the option at its start; docs/topics/lamp-shadows.md "The option").
    #[test]
    fn the_lamps_shadows_are_offered_at_every_level() {
        let s = SETTINGS.iter().find(|s| s.key == "rt_local_shadows").unwrap();
        assert_eq!(s.choices, QUALITY);
        assert!(matches!(s.when, When::Start(_)));
        assert!(!s.at_launch(), "in the file and the menu");
    }
}
