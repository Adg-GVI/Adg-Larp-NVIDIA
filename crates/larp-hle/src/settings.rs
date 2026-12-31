//! The layer's settings for the title (`larp_game::settings`): the
//! settings file beside the saves, the values it gives put into the
//! title's settings blocks at the title's own points, and the menu over
//! the game that changes them (F10, [`input`]).
//!
//! How a value reaches the title: at the entry of every
//! `frame_settings_mgr_apply` ([`applying`]), the block the title is about
//! to make current gets every value of ours, so the boot apply has them
//! before anything reads them. What this run puts in is fixed at the start
//! for an option that takes effect at the next start. An option that takes
//! effect while the title runs is changed the way the title's menu pages
//! change a setting: at the entry of the condition of the settings
//! manager's update ([`asking`]), which the title asks every frame, a copy
//! of the current block with the new value goes to the manager's set. The set keeps it as
//! pending, which the update then commits through the apply, or, for a
//! field of the title's restart list, as restart-pending with a frame
//! reset asked for, which the render thread commits at its next frame
//! boundary before it makes the renderer's resources again
//! (`larp_game::settings::When::Reset`).
//!
//! An option the title takes only at its start (the output size) is given
//! at the launch by its environment variable and is in neither the file nor
//! the menu (`larp_game::settings::Setting::at_launch`).

mod file;
mod menu;
#[cfg(test)]
mod menu_tests;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use larp_game::hooks::SettingsManager;
use larp_game::presets;
use larp_game::settings::{BLOCK_SIZE, Kind, READ_AT_RESET, SETTINGS, Setting, Target, When, size, size_of};

pub use menu::{
    APPLY, BACK, BUTTON, CONFIRM, DOWN, END, HOME, LEFT, NEXT_PAGE, PAGE_DOWN, PAGE_UP, PREV_PAGE, RESTART, RIGHT, TOGGLE, UNDO, UP, input,
};
// C3MENU3: for the entries in the title's own pause menu.
pub use menu::{exit_game, open_menu};
// C3MENU2: the menu at the title's start screen, and Enter game's A.
pub(crate) use menu::{leave_press, leave_tick, leaving};
pub(crate) use menu::{start_press, start_screen, start_tick, title_left};
// (ours, C3BENCH) Whether the menu is open (the benchmark's result waits for it to close).
pub use menu::menu_open;
// C3MENU: the Controls page waits for a key; the wheel's messages.
pub(crate) use menu::{capture, capturing, window_message};
pub(crate) use menu::script_pointer; // C3MENU3: `VICTORY_KEYS=@<file>`

/// An option's value: one of its choices, or `None`, the title's own (the
/// layer's, for one of the layer's options).
type Pick = Option<usize>;

struct Opt {
    def: &'static Setting,
    /// The file's value.
    wanted: Pick,
    /// What this run puts into the title: the file's value at the start for
    /// an option that takes effect at the next start, the last one given to
    /// the title for one that takes effect at once.
    running: Pick,
    /// A change of an option that takes effect at once, waiting for the
    /// manager's next update.
    queued: Option<Pick>,
    /// The title's own value as its blocks carry it where ours is not in
    /// them (read at its first apply for every option).
    title: Option<f64>,
    /// The environment's value, when a variable fixes the option: its text
    /// and the number.
    env: Option<(String, f64)>,
}

impl Opt {
    /// The number this run writes, if any.
    fn written(&self) -> Option<f64> {
        self.env
            .as_ref()
            .map(|e| e.1)
            .or_else(|| self.running.map(|i| self.def.choices[i].value))
            .or_else(|| self.ours())
    }

    /// C3LMB: what `default` is here where it is not the title's own: objects keep their detail twice as far (the
    /// user's choice for a PC, 2026-12-21; `docs/topics/lmb-ports.md` "Object distance"). `lod_scale = 1` is the title's.
    ///
    /// C3LIGHT: bounced light is at the title's own level again, the console's `medium`. C3NIGHT had made it `ultra` against light
    /// that crawled in small openings; `ultra` puts speckle and a hot spot on lit walls and smears shaded posts, and the longer
    /// memory of the light holds the openings at `medium` (`docs/topics/bounced-light.md` "The title's own levels").
    fn ours(&self) -> Option<f64> {
        match self.def.key {
            "lod_scale" => Some(2.0),
            // C3LIGHT: the sun's shadows near the camera by rays, as the PS5 Pro has them (`docs/topics/lamp-shadows.md`
            // "The sun by rays"): straight edges, at the frame time of the drawn ones, and the player's headlights get maps
            // four times as fine a side by the title's own rule.
            "rt_directional_shadows" if !larp_gpu::nort::off() => Some(2.0),
            // C3LIGHT: the lamps' too: the drawn maps of the title's Low have no hair in them, and their edges are less calm
            // (`docs/topics/lamp-shadows.md` "The option").
            "rt_local_shadows" if !larp_gpu::nort::off() => Some(2.0),
            // C3LIGHT: room for all the ray-tracing structures of a crowded street: 734 MB and 1,024 a frame, where the console's
            // level has 524 MB and 384 and what finds none leaves the scene for that frame, its shadow with it
            // (`docs/topics/smoove-ports.md` "The structures' room").
            "bvh_quality" if !larp_gpu::nort::off() => Some(3.0),
            _ => None,
        }
    }

    /// When a change takes effect in this run. One of the layer's own
    /// options does not go through the title's settings manager.
    fn when(&self, live: bool) -> When {
        match self.def.when {
            When::Now | When::Reset if !live && self.def.target.in_block() => {
                When::Start("no hook of the condition of the settings manager's update")
            }
            When::Reset if self.wants_reset() => {
                When::Start("no hook of the title's frame reset")
            }
            When::Reset if matches!(self.def.target, Target::Upscaler | Target::UpscalerScale | Target::Reflections) && !larp_gpu::dlss::live() => {
                When::Start("neither DLSS nor FSR is there, or no hook of the title's frame reset")
            }
            w => w,
        }
    }

    /// C3LIGHT: the title reads it only at its frame reset without asking for one itself, and the layer cannot ask for it
    /// in this run. (The tests' can, as the game's.)
    fn wants_reset(&self) -> bool {
        READ_AT_RESET.contains(&self.def.key) && !cfg!(test) && !larp_gpu::dlss::can_reset()
    }

    /// C3MENU3: what of the environment fixes it, as `NAME=value`.
    fn fixed(&self) -> Option<String> {
        let (text, _) = self.env.as_ref()?;
        Some(match self.def.env.filter(|_| listed(self.def.key).is_none()) {
            Some(var) => format!("{var}={text}"),
            None => format!("LARP_SET {}={text}", self.def.key),
        })
    }

    /// C3LMB: it can change by turns ([`turns`]): the title's own options, the render's size and the upscaler.
    fn turns(&self) -> bool {
        // (Not one the title sets once, at its start: `rt_local_shadows`.)
        self.def.target.in_block() && !matches!(self.def.when, When::Start(_)) && !self.wants_reset()
            || matches!(self.def.target, Target::Dlss5(_) | Target::PathTracing) // C3D5, C3PT
            // C3LIGHT: and what answers the title's upscaler, and what Ray Reconstruction is given of the reflections.
            || matches!(self.def.target, Target::UpscalerScale | Target::Upscaler | Target::Reflections) && larp_gpu::dlss::live()
    }

    /// Changes it for this run alone: at the settings manager's next update, or, the render's size, at the title's
    /// frame reset, which the layer asks for.
    fn turn(&mut self, to: Pick) {
        if self.def.target.in_block() {
            self.queued = Some(to);
        } else {
            self.running = to;
            ours(self.def.target, to.map(|i| self.def.choices[i].value));
        }
    }

    fn text(&self, pick: Pick) -> String {
        match pick {
            // C3DLAA: the render at the output's size by its upscaler's name for it (the file keeps `native`).
            Some(i) if self.def.target == Target::UpscalerScale && self.def.choices[i].value == 1.0 => {
                larp_gpu::dlss::native_name().to_owned()
            }
            Some(i) => self.def.choices[i].text.to_owned(),
            // C3LMB: it goes by the card.
            None if self.def.target == Target::UpscalerScale => {
                format!("default ({})", self.number(larp_gpu::dlss::default_scale()))
            }
            None if let Some(ours) = self.def.target.layer_default() => format!("default ({ours})"),
            // C3NIGHT: our own value for one of the title's options.
            None if let Some(v) = self.ours() => format!("default ({})", self.number(v)),
            None => match self.title {
                Some(v) => format!("title ({})", self.number(v)),
                None => "title".to_owned(),
            },
        }
    }

    /// A number as its choice's text if one has it.
    fn number(&self, v: f64) -> String {
        if let Some(c) = self.def.choices.iter().find(|c| (c.value - v).abs() < 1e-4) {
            return c.text.to_owned();
        }
        if let Target::OutputSize { .. } = self.def.target {
            let (w, h) = size_of(v);
            return format!("{w}x{h}");
        }
        let t = format!("{v:.3}");
        t.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

struct State {
    path: PathBuf,
    file: file::File,
    opts: Vec<Opt>,
    menu: menu::Menu,
    /// The title's settings manager as the hooks found it, and whether its
    /// update is hooked (changes at once).
    manager: Option<&'static SettingsManager>,
    live: bool,
    /// The title's first apply was seen.
    applied: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// A change waits for the manager's update: the one thing the update's
/// hook reads while none does.
static QUEUED: AtomicBool = AtomicBool::new(false);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The choice of `s` whose text is `value` (any case) or whose number it
/// is; `Some(None)` for `default`, `None` if it is neither.
fn parse(s: &Setting, value: &str) -> Option<Pick> {
    // C3DLAA: NVIDIA's name for a render at the output's size.
    let value = if s.target == Target::UpscalerScale && value.eq_ignore_ascii_case("dlaa") { "native" } else { value };
    if value.eq_ignore_ascii_case("default") {
        return Some(None);
    }
    if let Some(i) = s
        .choices
        .iter()
        .position(|c| c.text.eq_ignore_ascii_case(value))
    {
        return Some(Some(i));
    }
    let n = value.parse::<f64>().ok()?;
    s.choices
        .iter()
        .position(|c| (c.value - n).abs() < 1e-4)
        .map(Some)
}

/// C3CH3: `value` as a number for an option that is a fraction of the title's block, whether or not the menu offers
/// it: above 0 and at most four times the most it offers.
fn beyond(s: &Setting, value: &str) -> Option<f64> {
    let most = s.choices.iter().map(|c| c.value).fold(0.0, f64::max);
    let scale = matches!(s.target, Target::Field { kind: Kind::F32, .. });
    value.parse::<f64>().ok().filter(|n| scale && *n > 0.0 && *n <= 4.0 * most)
}

/// C3LMB: any option for one run, by the file's own key: `LARP_SET=lod_scale=1.5;ui=...`
/// (`,` between them too: a run's `-Extra` parts at `;`).
///
/// C3LIGHT: and `preset=PS5 Pro` for every level of one of the menu's presets, each still its own if it is named too. What
/// the list puts at its `default` is not here: [`load`] does that.
fn listed(key: &str) -> Option<String> {
    let all = std::env::var("LARP_SET").ok()?;
    named(&all).into_iter().find(|(k, v)| k == key && !v.eq_ignore_ascii_case("default")).map(|(_, v)| v)
}

/// C3LIGHT: options and the values a variable names for them.
type Named = Vec<(String, String)>;

/// C3LIGHT: whether this run has the title's ray tracing, by its variables and the file ([`load`]): a preset's levels go by
/// it.
static RAYS: AtomicBool = AtomicBool::new(true);

/// C3LIGHT: the options and values a list of `LARP_SET`'s kind names, a preset as its levels after those named alone.
fn named(list: &str) -> Named {
    let pairs = || list.split([';', ',']).filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.trim(), v.trim()));
    let mut out: Named = pairs().filter(|p| p.0 != "preset").map(|(k, v)| (k.to_owned(), v.to_owned())).collect();
    for (_, name) in pairs().filter(|p| p.0 == "preset") {
        let Some(preset) = presets::named(name) else {
            tracing::warn!("settings: preset={name} is none of the presets, not used");
            continue;
        };
        for row in presets::LEVELS.iter().filter(|r| !pairs().any(|p| p.0 == r.0)) {
            let text = presets::level(row, preset, RAYS.load(Ordering::Relaxed));
            out.push((row.0.to_owned(), if text == presets::DEFAULT { "default" } else { text }.to_owned()));
        }
    }
    out
}

/// The environment's value for `s`, if a variable fixes it.
fn env(s: &Setting) -> Option<(String, f64)> {
    if let Some(text) = listed(s.key) {
        if let Some(Some(i)) = parse(s, &text) {
            return Some((text, s.choices[i].value));
        }
        // C3CH3: a scale the menu does not offer, to load the title past its own limits in a run.
        if let Some(n) = beyond(s, &text) {
            tracing::info!("settings: LARP_SET {}={n}, a value the menu does not offer", s.key);
            return Some((text, n));
        }
        tracing::warn!("settings: LARP_SET {}={text} is not a value this option takes, not used", s.key);
    }
    let var = s.env?;
    let text = std::env::var(var).ok()?;
    let value = match s.target {
        // (C3DLAA: by name too, `dlaa` among them.)
        Target::UpscalerScale => match parse(s, text.trim()) {
            Some(Some(i)) => Some(s.choices[i].value),
            _ => text.trim().parse::<f64>().ok().filter(|v| (0.33..=1.0).contains(v)),
        },
        Target::Field { .. } => text
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|r| (1..=1000).contains(r))
            .map(f64::from),
        // One of the option's own values, by its text, or its number; off
        // also leaves the title's upscaler unhooked
        // (`larp_gpu::dlss::wanted`).
        Target::Upscaler | Target::FrameGenerator => match text.trim() {
            "0" if s.target == Target::Upscaler => Some(0.0),
            "1" => Some(1.0),
            "2" => Some(2.0),
            "3" => Some(3.0), // C3XEFG, C3RR
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // A strength from 0 to 1, or off.
        Target::Sharpening => match text.trim() {
            t if t.eq_ignore_ascii_case("off") => Some(0.0),
            t => t.parse::<f64>().ok().filter(|v| (0.0..=1.0).contains(v)),
        },
        // One of the option's own values, by its text.
        Target::Reflex => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text.trim())).map(|c| c.value),
        // The same, or the variable's numbers: 0 none, 1 or 2 one picture
        // to each frame, 3 two, 4 three.
        Target::FrameGeneration => match text.trim() {
            "0" => Some(0.0),
            "1" | "2" => Some(1.0),
            "3" => Some(2.0),
            "4" => Some(3.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // C3DISPLAY: `VICTORY_WIDE`'s words (`crate::widescreen::Output::parse`); the
        // widescreen patch reads the variable itself.
        Target::Display => crate::widescreen::Output::parse(Some(&text)).map(|_| {
            s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text.trim())).map_or(-1.0, |c| c.value)
        }),
        // C3HDR: off or on, or 0 and 1.
        Target::Hdr => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // C3NORT: off or on, or 0 and 1.
        Target::RayTracing => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // C3FIDELITY: off or on, or 0 and 1.
        Target::BlackBars => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // C3RAW: raw or filtered, or 1 and 0.
        Target::Reflections => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // C3PT: off, contact or full, or 0 to 2.
        Target::PathTracing => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            "2" => Some(2.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // C3CONSOLE: series-x or series-s (x, s, 0, 1 too).
        Target::Console => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            t if t.eq_ignore_ascii_case("x") => Some(0.0),
            t if t.eq_ignore_ascii_case("s") => Some(1.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // borderless or windowed, or 1 and 0.
        Target::WindowMode => match text.trim() {
            "1" => Some(1.0),
            "0" => Some(0.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // One of the title's sizes, by its text (`2560x1440`).
        Target::OutputSize { .. } => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(text.trim())).map(|c| c.value),
        // The levels down, 0 to 2, or one of the option's own values.
        Target::TextureDetail => match text.trim() {
            "0" => Some(0.0),
            "1" => Some(1.0),
            "2" => Some(2.0),
            t => s.choices.iter().find(|c| c.text.eq_ignore_ascii_case(t)).map(|c| c.value),
        },
        // C3DLSS5: one of the option's own values by its text, or a
        // number within them.
        Target::Dlss5(_) => {
            let t = text.trim();
            let lo = s.choices.iter().map(|c| c.value).fold(f64::MAX, f64::min);
            let hi = s.choices.iter().map(|c| c.value).fold(f64::MIN, f64::max);
            s.choices
                .iter()
                .find(|c| c.text.eq_ignore_ascii_case(t))
                .map(|c| c.value)
                .or_else(|| t.parse::<f64>().ok().filter(|v| (lo..=hi).contains(v)))
        }
    };
    match value {
        Some(v) => Some((text.trim().to_owned(), v)),
        None => {
            tracing::warn!("settings: {var}={text} is not a value this option takes, not used");
            None
        }
    }
}

/// Gives the layer the value of one of its own options that takes effect
/// while the title runs (`None`: its default); nothing for the others.
fn ours(target: Target, value: Option<f64>) {
    use larp_gpu::reflex::{self, Mode};
    match target {
        Target::Reflex => reflex::set(match value {
            Some(0.0) => Mode::Off,
            Some(2.0) => Mode::Boost,
            _ => Mode::On,
        }),
        Target::FrameGeneration => {
            larp_gpu::dlssfg::ask(value.unwrap_or(0.0) as u32);
        }
        Target::Upscaler => larp_gpu::dlss::ask_upscaler(value.map(|v| v as u32)),
        Target::UpscalerScale => larp_gpu::dlss::ask_scale(value),
        Target::Reflections => larp_gpu::rrraw::ask(value.is_none_or(|v| v != 0.0)), // C3RAW
        Target::BlackBars => crate::bars::ask(value.is_none_or(|v| v != 0.0)), // C3FIDELITY
        Target::PathTracing => larp_gpu::pt::ask(value.unwrap_or(0.0) as u32), // C3PT
        Target::Sharpening => larp_gpu::sharpen::ask(value.unwrap_or(0.0)),
        Target::FrameGenerator => larp_gpu::dlssfg::ask_generator(value.map(|v| v as u32)),
        Target::TextureDetail => larp_gpu::cardmem::ask_texture_drop(value.unwrap_or(0.0) as u32),
        // C3DLSS5.
        Target::Dlss5(k) => {
            use larp_game::settings::Dlss5Knob as K;
            use larp_gpu::dlss5::Knob;
            let knob = match k {
                K::On => Knob::On,
                K::Intensity => Knob::Intensity,
                K::Structure => Knob::Structure,
                K::Tone => Knob::Tone,
                K::Model => Knob::Model,
                K::Characters => Knob::Characters,
            };
            larp_gpu::dlss5::set(knob, value);
        }
        // C3DISPLAY: the window now and when it shows; the display size at the start
        // (`crate::widescreen`, [`display_choice`]).
        Target::WindowMode => larp_gpu::ask_window_mode(value.is_none_or(|v| v != 0.0)),
        // C3HDR: until the title asks, at its start (later changes wait for the next).
        Target::Hdr => larp_gpu::hdr::ask(value.is_some_and(|v| v != 0.0)),
        // C3CONSOLE: read once before the title starts ([`console_choice`]).
        // C3NORT: read once before the title starts ([`ray_tracing_choice`]).
        Target::Display | Target::Console | Target::RayTracing | Target::Field { .. } | Target::OutputSize { .. } => {}
    }
}

/// C3NORT: whether the environment (`LARP_RAY_TRACING`) or the file has the title's ray
/// tracing on; `None` for the default (on). Known from [`load`] on.
pub fn ray_tracing_choice() -> Option<bool> {
    let guard = state();
    let s = guard.as_ref()?;
    let o = s.opts.iter().find(|o| o.def.target == Target::RayTracing)?;
    let v = o.env.as_ref().map(|(_, v)| *v).or_else(|| o.running.map(|i| o.def.choices[i].value))?;
    Some(v != 0.0)
}

/// C3NORT: whether the environment (`LARP_RAY_TRACING`) fixes the title's ray tracing, and to
/// what. Known from [`load`] on.
pub fn ray_tracing_env() -> Option<bool> {
    let guard = state();
    let s = guard.as_ref()?;
    let o = s.opts.iter().find(|o| o.def.target == Target::RayTracing)?;
    o.env.as_ref().map(|(_, v)| *v != 0.0)
}

/// C3NORT (the user, 2026-12-10): the launch found a card without ray tracing: the file's
/// `ray_tracing` becomes `off`, written at once, for this run and the next. The value it had (its
/// text), if it was not off already; `None` otherwise. The environment's value is not changed.
pub fn ray_tracing_off_for_card() -> Option<String> {
    let mut guard = state();
    let s = guard.as_mut()?;
    let o = s.opts.iter().position(|o| o.def.target == Target::RayTracing)?;
    let def = s.opts[o].def;
    let off = def.choices.iter().position(|c| c.value == 0.0)?;
    s.opts[o].running = Some(off);
    // C3LIGHT: a preset a variable names was read as for a card with ray tracing.
    if s.opts[o].env.is_none() && RAYS.swap(false, Ordering::Relaxed) {
        for o in &mut s.opts {
            o.env = env(o.def);
        }
    }
    if s.opts[o].wanted == Some(off) {
        return None;
    }
    let was = s.opts[o].text(s.opts[o].wanted);
    s.opts[o].wanted = Some(off);
    s.file.set(def.key, def.choices[off].text, def.page);
    match save(&s.path, &s.file.text()) {
        Ok(()) => println!("settings       {}: {} {was} -> off (the card has no ray tracing)", s.path.display(), def.key),
        Err(e) => tracing::warn!("settings: {} not written ({e}): ray_tracing off for this run only", s.path.display()),
    }
    Some(was)
}

/// C3CONSOLE: whether the environment (`LARP_CONSOLE`) or the file asks for the Series S;
/// `None` for the default (Series X). Known from [`load`] on.
pub fn console_choice() -> Option<bool> {
    let guard = state();
    let s = guard.as_ref()?;
    let o = s.opts.iter().find(|o| o.def.target == Target::Console)?;
    let v = o.env.as_ref().map(|(_, v)| *v).or_else(|| o.running.map(|i| o.def.choices[i].value))?;
    Some(v != 0.0)
}

/// C3HUNT: the display size for this run, including `LARP_SET`. The widescreen patch
/// checks `VICTORY_WIDE` first. Use the choice's text even for a numeric setting.
pub fn display_choice() -> Option<String> {
    let guard = state();
    let s = guard.as_ref()?;
    let o = s.opts.iter().find(|o| o.def.target == Target::Display)?;
    o.written().map(|value| o.number(value))
}

/// How one of the layer's own options stands, where it can say: a line
/// for the menu, empty with nothing to say.
fn ours_status(target: Target) -> String {
    match target {
        Target::Reflex => larp_gpu::reflex::status(),
        Target::FrameGeneration => larp_gpu::dlssfg::status(),
        Target::Upscaler | Target::UpscalerScale => larp_gpu::dlss::status(),
        Target::Reflections => larp_gpu::rrraw::option_status(), // C3RAW
        Target::BlackBars => crate::bars::option_status(), // C3FIDELITY
        Target::PathTracing => larp_gpu::pt::status(), // C3PT
        Target::Sharpening => larp_gpu::sharpen::status(),
        Target::FrameGenerator => larp_gpu::dlssfg::status(),
        Target::TextureDetail => larp_gpu::cardmem::texture_drop_status(),
        Target::Dlss5(_) => larp_gpu::dlss5::status(), // C3DLSS5
        // C3DISPLAY.
        Target::Display => crate::widescreen::output()
            .map_or_else(|| "This run: the title's own 16:9 size.".to_owned(), |(w, h)| format!("This run: {w}x{h}.")),
        Target::Hdr => larp_gpu::hdr::status(), // C3HDR
        Target::Console => format!("This run: {}.", crate::console::current().name()), // C3CONSOLE
        Target::RayTracing => larp_gpu::nort::status(), // C3NORT
        Target::WindowMode | Target::Field { .. } | Target::OutputSize { .. } => String::new(),
    }
}

/// Writes the file's text, through a new file put in its place.
fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("ini.new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, path)
}

/// Reads the settings file at `path`, writing it with its defaults first
/// if there is none, and says in the log what it changes. Call before the
/// title runs.
pub fn load(path: PathBuf) {
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let text = file::default_text();
            match save(&path, &text) {
                Ok(()) => println!(
                    "settings       {} written with its defaults",
                    path.display()
                ),
                Err(e) => tracing::warn!(
                    "settings: {} not written ({e}), the defaults are used",
                    path.display()
                ),
            }
            text
        }
        Err(e) => {
            tracing::warn!(
                "settings: {} not read ({e}), the defaults are used",
                path.display()
            );
            String::new()
        }
    };
    let file = file::File::parse(&text);
    // C3LIGHT: what `LARP_SET` puts at its default, whatever the file has.
    let list = std::env::var("LARP_SET").map(|all| named(&all)).unwrap_or_default();
    let at_default = |key: &str| list.iter().any(|(k, v)| k == key && v.eq_ignore_ascii_case("default"));
    // Before a preset's levels are asked for below.
    if let Some(def) = SETTINGS.iter().find(|d| d.target == Target::RayTracing) {
        let of_file = file.entries().filter(|e| e.key == def.key).filter_map(|e| parse(def, e.value)).last().flatten();
        let of_file = of_file.filter(|_| !at_default(def.key)).map(|i| def.choices[i].value);
        RAYS.store(env(def).map(|e| e.1).or(of_file) != Some(0.0), Ordering::Relaxed);
    }
    let mut opts: Vec<Opt> = SETTINGS
        .iter()
        .map(|def| Opt {
            def,
            wanted: None,
            running: None,
            queued: None,
            title: None,
            env: env(def),
        })
        .collect();
    for line in file.strays() {
        tracing::warn!(
            "settings: {} line {line}: not a `key = value` line, ignored",
            path.display()
        );
    }
    for e in file.entries() {
        let Some(o) = opts.iter_mut().find(|o| o.def.key == e.key) else {
            // C3MENU3: the add-ons' switches, read by their list (`larp_addon::start`), and the mod menu's
            // before it was one (`larp_addon::Addon::before`).
            if e.key == "mod_menu" || e.key == "owned_addons" || addon_key(e.key) {
                continue;
            }
            // C3RUMBLE: the Game page's rumble strength, over VICTORY_RUMBLE.
            if e.key == menu::RUMBLE_KEY {
                match e.value.trim().trim_end_matches('%').trim().parse::<u32>() {
                    Ok(p) if p <= 100 => crate::modules::vinput::glue::settings::choose("VICTORY_RUMBLE", p.to_string()),
                    _ => tracing::warn!("settings: {} line {}: rumble `{}` is not 0 to 100, ignored", path.display(), e.line, e.value),
                }
                continue;
            }
            // C3LMB: the picture's darker edges.
            if e.key == crate::lmb::VIGNETTE_KEY {
                if !crate::lmb::vignette_from_file(e.value) {
                    tracing::warn!("settings: {} line {}: vignette `{}` is not on or off, ignored", path.display(), e.line, e.value);
                }
                continue;
            }
            // Builds differ in their add-ons (a dev build has one more), and the file goes from one to the other.
            if e.key.starts_with("addon_") {
                tracing::info!("settings: {} line {}: `{}` names no add-on of this build", path.display(), e.line, e.key);
                continue;
            }
            tracing::warn!(
                "settings: {} line {}: unknown key `{}`, ignored",
                path.display(),
                e.line,
                e.key
            );
            continue;
        };
        if o.def.at_launch() {
            // Not read from the file; `default` there asks for nothing.
            if !e.value.eq_ignore_ascii_case("default") {
                tracing::warn!(
                    "settings: {} line {}: {} is given at the launch ({}), not in this file; ignored",
                    path.display(),
                    e.line,
                    e.key,
                    o.def.env.unwrap_or_default()
                );
            }
            continue;
        }
        match parse(o.def, e.value) {
            Some(pick) => o.wanted = pick,
            None => tracing::warn!(
                "settings: {} line {}: `{}` is not a value of {} ({}), ignored",
                path.display(),
                e.line,
                e.value,
                e.key,
                file::values(o.def)
            ),
        }
    }
    let mut put = Vec::new();
    for o in &mut opts {
        // (`wanted` stays the file's: the menu shows and keeps that.)
        let default = o.env.is_none() && at_default(o.def.key);
        o.running = if default { None } else { o.wanted };
        if default {
            put.push(o.def.key);
        }
        ours(o.def.target, o.written());
    }
    let set: Vec<String> = opts
        .iter()
        .filter(|o| o.wanted.is_some())
        .map(|o| format!("{}={}", o.def.key, o.text(o.wanted)))
        .collect();
    let fixed: Vec<String> = opts
        .iter()
        .filter_map(|o| {
            o.env
                .as_ref()
                .map(|(t, _)| format!("{}={t} ({})", o.def.key, o.def.env.unwrap_or_default()))
        })
        .collect();
    println!(
        "settings       {}: {}{}{}",
        path.display(),
        if set.is_empty() {
            "every option at default (the title's own values)".to_owned()
        } else {
            format!(
                "{} of {} options set: {}",
                set.len(),
                opts.iter().filter(|o| !o.def.at_launch()).count(),
                set.join(", ")
            )
        },
        if fixed.is_empty() {
            String::new()
        } else {
            format!("; fixed by the environment: {}", fixed.join(", "))
        },
        if put.is_empty() {
            String::new()
        } else {
            format!("; at their default in this run, by LARP_SET: {}", put.join(", "))
        }
    );
    for o in opts.iter().filter(|o| matches!(o.def.target, Target::OutputSize { .. })) {
        let given = match &o.env {
            Some((_, v)) => format!("{} from {}", o.number(*v), o.def.env.unwrap_or_default()),
            None => "the title's own, its saved setting".to_owned(),
        };
        println!("resolution     the title's output size this run: {given}");
    }
    *state() = Some(State {
        path,
        file,
        opts,
        menu: menu::Menu::default(),
        manager: None,
        live: false,
        applied: false,
    });
}

/// C3MENU3: whether `key` is the switch of an add-on this run knows (any `addon_` key before they are named).
fn addon_key(key: &str) -> bool {
    let known = larp_addon::all();
    key.starts_with("addon_") && (known.is_empty() || known.iter().any(|(a, _)| a.info().key() == key))
}

/// The output size this run asks for (the environment's); `None` where the
/// title keeps its own saved one. Known from [`load`] on.
pub fn output_size() -> Option<(u32, u32)> {
    let guard = state();
    let s = guard.as_ref()?;
    let o = s.opts.iter().find(|o| matches!(o.def.target, Target::OutputSize { .. }))?;
    o.env.as_ref().map(|(_, v)| size_of(*v))
}

/// The title's settings manager is hooked: its apply always, its update's
/// condition if `live` (else every change waits for the next start).
pub fn hooked(manager: &'static SettingsManager, live: bool) {
    if let Some(s) = state().as_mut() {
        s.manager = Some(manager);
        s.live = live;
    }
    #[cfg(feature = "diagnostics")]
    if live {
        let _ = count::TABLE.set(manager);
        larp_gpu::on_report(count::report);
    }
}

/// Diagnostics: what the hooks of the manager's update and of its condition
/// saw since the last report, so a run's log says whether a change made in
/// the menu was given, held by a flag of the manager ([`asking`] gives
/// nothing while either is set), and committed by an update.
#[cfg(feature = "diagnostics")]
mod count {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use larp_game::hooks::SettingsManager;

    /// The manager's offsets, read at every entry without the state's lock.
    pub(super) static TABLE: OnceLock<&'static SettingsManager> = OnceLock::new();
    /// Updates entered, and times the update's condition was asked.
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static ASKED: AtomicU64 = AtomicU64::new(0);
    /// Of them, with the pending flag set and with the restart flag set at
    /// entry, whether or not a change of ours waited.
    static PENDING: AtomicU64 = AtomicU64::new(0);
    static RESTART: AtomicU64 = AtomicU64::new(0);
    /// Of them, with a change of ours waiting, and of those held by a flag.
    static WAITING: AtomicU64 = AtomicU64::new(0);
    static HELD: AtomicU64 = AtomicU64::new(0);
    /// Sets of ours given, and of those the title took as no change.
    static GIVEN: AtomicU64 = AtomicU64::new(0);
    static UNCHANGED: AtomicU64 = AtomicU64::new(0);

    /// At the update's entry.
    ///
    /// # Safety
    /// As [`super::updating`].
    pub(super) unsafe fn entered(manager: usize) {
        CALLS.fetch_add(1, Relaxed);
        let Some(m) = TABLE.get() else { return };
        // SAFETY: the manager's flag bytes (the caller; offsets of the table).
        let (pending, restart) = unsafe {
            (
                ((manager + m.pending_flag_at) as *const u8).read() != 0,
                ((manager + m.restart_flag_at) as *const u8).read() != 0,
            )
        };
        PENDING.fetch_add(u64::from(pending), Relaxed);
        RESTART.fetch_add(u64::from(restart), Relaxed);
    }

    pub(super) fn asked() {
        ASKED.fetch_add(1, Relaxed);
    }

    pub(super) fn waiting() {
        WAITING.fetch_add(1, Relaxed);
    }

    pub(super) fn held() {
        HELD.fetch_add(1, Relaxed);
    }

    pub(super) fn given(changed: bool) {
        GIVEN.fetch_add(1, Relaxed);
        UNCHANGED.fetch_add(u64::from(!changed), Relaxed);
    }

    /// The report's line: when the update ran or a change of ours waits.
    pub(super) fn report() {
        let take = |c: &AtomicU64| c.swap(0, Relaxed);
        let (calls, asked) = (take(&CALLS), take(&ASKED));
        let (pending, restart) = (take(&PENDING), take(&RESTART));
        let (waiting, held) = (take(&WAITING), take(&HELD));
        let (given, unchanged) = (take(&GIVEN), take(&UNCHANGED));
        let queued = super::QUEUED.load(Relaxed);
        if calls == 0 && given == 0 && !queued {
            return;
        }
        tracing::debug!(
            "settings manager's update since the last report: {calls} calls, at entry the pending flag set in \
             {pending} and the restart flag in {restart}; its condition asked {asked} times, {waiting} with a \
             change of ours waiting, {held} of them held by a flag; {given} sets given ({unchanged} taken as no \
             change); a change of ours waiting now: {}",
            if queued { "yes" } else { "no" }
        );
    }
}

/// Reads a field of a settings block.
///
/// # Safety
/// `block` must be a settings block of [`BLOCK_SIZE`] bytes.
unsafe fn read(block: *const u8, at: usize, kind: Kind) -> f64 {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => f64::from(p.read()),
            Kind::U32 => f64::from(p.cast::<u32>().read_unaligned()),
            Kind::I32 => f64::from(p.cast::<i32>().read_unaligned()),
            Kind::F32 => f64::from(p.cast::<f32>().read_unaligned()),
        }
    }
}

/// Writes a field of a settings block.
///
/// # Safety
/// As [`read`], and the block writable.
unsafe fn write(block: *mut u8, at: usize, kind: Kind, v: f64) {
    // SAFETY: inside the block, by the caller and the table.
    unsafe {
        let p = block.add(at);
        match kind {
            Kind::Bool => p.write(u8::from(v != 0.0)),
            Kind::U32 => p.cast::<u32>().write_unaligned(v as u32),
            Kind::I32 => p.cast::<i32>().write_unaligned(v as i32),
            Kind::F32 => p.cast::<f32>().write_unaligned(v as f32),
        }
    }
}

/// The value an option has in a settings block; `None` for one of the
/// layer's own options.
///
/// # Safety
/// As [`read`].
unsafe fn get(block: *const u8, target: Target) -> Option<f64> {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => Some(read(block, at, kind)),
            Target::OutputSize { width_at, height_at } => Some(size(
                read(block, width_at, Kind::U32) as u32,
                read(block, height_at, Kind::U32) as u32,
            )),
            Target::UpscalerScale
            | Target::Reflex
            | Target::Upscaler
            | Target::Sharpening
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::Display
            | Target::WindowMode
            | Target::Hdr // C3HDR
            | Target::Console // C3CONSOLE
            | Target::RayTracing // C3NORT
            | Target::Reflections // C3RAW
            | Target::BlackBars // C3FIDELITY
            | Target::PathTracing // C3PT
            | Target::Dlss5(_) => None, // C3DLSS5: Dlss5; C3DISPLAY
        }
    }
}

/// Puts an option's value into a settings block; nothing for one of the
/// layer's own options.
///
/// # Safety
/// As [`write`].
unsafe fn put(block: *mut u8, target: Target, v: f64) {
    // SAFETY: the caller's block; the offsets lie inside it (the table).
    unsafe {
        match target {
            Target::Field { at, kind } => write(block, at, kind, v),
            Target::OutputSize { width_at, height_at } => {
                let (w, h) = size_of(v);
                write(block, width_at, Kind::U32, f64::from(w));
                write(block, height_at, Kind::U32, f64::from(h));
            }
            Target::UpscalerScale
            | Target::Reflex
            | Target::Upscaler
            | Target::Sharpening
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::Display
            | Target::WindowMode
            | Target::Hdr // C3HDR
            | Target::Console // C3CONSOLE
            | Target::RayTracing // C3NORT
            | Target::Reflections // C3RAW
            | Target::BlackBars // C3FIDELITY
            | Target::PathTracing // C3PT
            | Target::Dlss5(_) => {} // C3DLSS5: Dlss5; C3DISPLAY
        }
    }
}

/// At the entry of `frame_settings_mgr_apply(manager, block, flag)`: our
/// values into `block`, which the title is about to make current; the
/// title's own values read from it first where ours are not in it.
///
/// # Safety
/// `block` must be the title's settings block, [`BLOCK_SIZE`] bytes,
/// writable, and not read by another thread meanwhile.
pub unsafe fn applying(block: *mut u8) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let first = !s.applied;
    s.applied = true;
    let mut ours = Vec::new();
    for o in &mut s.opts {
        // SAFETY: the caller's block.
        let Some(was) = (unsafe { get(block, o.def.target) }) else {
            continue;
        };
        #[cfg(feature = "monitors")]
        if o.def.key == "bvh_quality" {
            tracing::info!(was, written = ?o.written(), first, "C3HUNT BVH apply");
        }
        match o.written() {
            None => o.title = Some(was),
            Some(v) => {
                if first {
                    o.title = Some(was);
                }
                // SAFETY: as above, and writable (the caller).
                unsafe { put(block, o.def.target, v) };
                if first {
                    ours.push(format!(
                        "{} {} (the title's {})",
                        o.def.key,
                        o.number(v),
                        o.number(was)
                    ));
                }
                if o.def.env == Some("LARP_FRAME_RATE") && o.env.is_some() && was != v {
                    println!(
                        "frame rate     the title's settings held a cap of {was} frames a second: made {v} (LARP_FRAME_RATE)"
                    );
                }
            }
        }
    }
    // C3HUNT: the applied local shadow level predicts demand in the next reset.
    #[cfg(feature = "monitors")]
    larp_gpu::resetspan::local_quality(
        s.opts.iter().find(|o| o.def.key == "local_shadow_quality").and_then(|o| o.written().or(o.title))
    );
    // C3LMB: what is held each frame after this apply (`crate::lmb::frame`).
    crate::lmb::applied(s.opts.iter().find(|o| o.def.key == "lod_scale").and_then(Opt::written));
    // C3RR: at `ultra` the title draws its reflections at the render's own size. C3NIGHT: not with its side placed (`crate::rrtitle`).
    let light = s.opts.iter().find(|o| o.def.key == "global_illumination_quality");
    let best = light.and_then(|o| o.written().or(o.title)).is_some_and(|v| v >= 3.0);
    larp_gpu::rr::reflections_full(best && crate::rrtitle::whole_at_best());
    // SAFETY: the caller's block, writable.
    unsafe { ui_layout(block, first) };
    // SAFETY: the caller's block, writable.
    unsafe { hdr_fields(block, first) };
    if first {
        let own: Vec<String> = s.opts.iter().filter_map(|o| Some(format!("{}={}", o.def.key, o.number(o.title?)))).collect();
        tracing::info!("settings: the title's own values: {}", own.join(" "));
        println!(
            "settings       the title's first settings apply: {}",
            if ours.is_empty() {
                "nothing of ours in it".to_owned()
            } else {
                format!("ours put in: {}", ours.join(", "))
            }
        );
    }
}

/// C3HDR: at the first apply, the title's HDR fields as its block
/// holds them, named (`larp_game::settings::HDR_FIELDS`: the line checks the
/// layout against the title's settings.xml); with HDR on for this run
/// (`larp_gpu::hdr::on`), the title's own `hdr` put on in every block, as a
/// console on an HDR TV has it (the parser's default).
///
/// # Safety
/// As [`write`].
unsafe fn hdr_fields(block: *mut u8, first: bool) {
    use larp_game::settings::{HDR_FIELD, HDR_FIELDS};
    if first {
        // SAFETY: the caller's block; the offsets lie inside it.
        let fields: Vec<String> =
            HDR_FIELDS.iter().map(|&(name, at, kind)| format!("{name}={}", unsafe { read(block, at, kind) })).collect();
        tracing::info!(hdr_on = larp_gpu::hdr::on(), "settings: the title's HDR fields: {}", fields.join(" "));
    }
    if larp_gpu::hdr::on() {
        // SAFETY: as above, writable.
        let was = unsafe { read(block, HDR_FIELD, Kind::Bool) };
        if was == 0.0 {
            // SAFETY: as above.
            unsafe { write(block, HDR_FIELD, Kind::Bool, 1.0) };
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Ordering::Relaxed) {
                tracing::info!("settings: the title's hdr put on (HDR is on this run)");
            }
        }
    }
}

/// C3HDR5: where the title keeps its HDR levels, its paper white and its peak
/// (`larp_gpu::hdr::levels_at`).
///
/// # Safety
/// As there: each a `u32` of the title's image, mapped for the life of the process.
pub unsafe fn hdr_levels_at(white: usize, peak: usize) {
    // SAFETY: the caller's.
    unsafe { larp_gpu::hdr::levels_at(white, peak) };
}

/// The output size this run's first settings apply made current: the size
/// the title makes its targets at, once (`(0, 0)` before it).
static RUN_OUTPUT: std::sync::Mutex<(u32, u32)> = std::sync::Mutex::new((0, 0));

/// Called once with the run's output size at the first settings apply,
/// before the title makes its back buffers ([`on_output`]).
static ON_OUTPUT: std::sync::OnceLock<Box<dyn Fn(u32, u32) + Send + Sync>> = std::sync::OnceLock::new();

/// `f` is called once with the run's output size, at the title's first
/// settings apply: the size whichever way it was chosen (the environment,
/// or the title's own saved one), for what must be sized from it
/// before the title makes its back buffers (`apps/larp` hooks'
/// `backbuffer_budget`).
pub fn on_output(f: impl Fn(u32, u32) + Send + Sync + 'static) {
    let _ = ON_OUTPUT.set(Box::new(f));
}

/// Retail b99f876b: the UI plane (the video settings' `uiOverlay` +0x638 and
/// `uiResolution` +0x63C, +0x640). With it on, the title makes a second set
/// of back buffers at that size, draws its interface into it and hands both
/// planes over (`larp_gpu` planes stretches each over the window). With an
/// output other than 4K it is on at 4K, as the back-buffer budget sized for
/// that output expects (`apps/larp` hooks' `backbuffer_budget`); at 4K it is
/// off, as the stock budget expects (a flag the title saved from a run at
/// another size would otherwise stay on). The size is the run's, from its
/// first apply: the title makes its back buffers once.
///
/// # Safety
/// `block` must be the title's settings block, writable.
unsafe fn ui_layout(block: *mut u8, first: bool) {
    let Some((width_at, height_at)) = SETTINGS.iter().find_map(|d| match d.target {
        Target::OutputSize { width_at, height_at } => Some((width_at, height_at)),
        _ => None,
    }) else {
        return;
    };
    let mut run = RUN_OUTPUT.lock().unwrap_or_else(|e| e.into_inner());
    // C3EXTRAS (ours): the screen's shape (`VICTORY_WIDE`, `crate::widescreen`) is the run's
    // output, with no UI plane, as at 4K.
    let wide = crate::widescreen::output();
    // SAFETY: inside the block (the table), by the caller.
    unsafe {
        if let Some((w, h)) = wide {
            write(block, width_at, Kind::U32, f64::from(w));
            write(block, height_at, Kind::U32, f64::from(h));
        }
        if first {
            *run = (read(block, width_at, Kind::U32) as u32, read(block, height_at, Kind::U32) as u32);
            println!(
                "ui layout      output {}x{}; the title's UI plane as it came: on {}, {}x{}",
                run.0,
                run.1,
                read(block, 0x638, Kind::Bool),
                read(block, 0x63C, Kind::U32),
                read(block, 0x640, Kind::U32)
            );
            if let Some(f) = ON_OUTPUT.get() {
                f(run.0, run.1);
            }
        }
        match *run {
            (0, _) | (_, 0) => {}
            (3840, 2160) => write(block, 0x638, Kind::Bool, 0.0),
            run if Some(run) == wide => write(block, 0x638, Kind::Bool, 0.0), // C3EXTRAS
            _ => {
                write(block, 0x638, Kind::Bool, 1.0);
                write(block, 0x63C, Kind::U32, 3840.0);
                write(block, 0x640, Kind::U32, 2160.0);
            }
        }
    }
}

/// C3LIGHT: a set of `LARP_SET_TURNS`: its words and what they name.
type Set = (String, Named);

/// C3LIGHT: the sets of `LARP_SET_TURNS`, parted by `|`. One left empty names nothing and keeps its place; no sets where
/// nothing is named at all.
fn sets(all: &str) -> Vec<Set> {
    let sets: Vec<Set> = all.split('|').map(|set| (set.trim().to_owned(), named(set))).collect();
    if sets.iter().all(|set| set.1.is_empty()) { Vec::new() } else { sets }
}

/// C3LIGHT: this run's sets. First asked for by [`sun_shadows`], after [`load`] knows of the ray tracing.
fn turn_sets() -> &'static [Set] {
    static SETS: std::sync::OnceLock<Vec<Set>> = std::sync::OnceLock::new();
    SETS.get_or_init(|| sets(&std::env::var("LARP_SET_TURNS").unwrap_or_default()))
}

/// C3LIGHT: the number the sets have for `key`: of the first that names another than the run's `own`.
fn turned(sets: &[Set], key: &str, own: f64) -> Option<f64> {
    let def = SETTINGS.iter().find(|d| d.key == key)?;
    let texts = sets.iter().filter_map(|set| set.1.iter().find(|(k, _)| k == key));
    texts.filter_map(|(_, text)| Some(def.choices[parse(def, text)??].value)).find(|v| *v != own)
}

/// C3LIGHT: the pipelines made ahead for a reset follow the sun shadows' level, the run's own and a turn's. To be called
/// once the console is set: where none is named, the title's own is `high` (2) on a Series X and `medium` (1) on a Series S
/// (`larp_game::presets`).
pub fn sun_shadows() {
    const KEY: &str = "directional_shadow_quality";
    let named = state().as_ref().and_then(|s| s.opts.iter().find(|o| o.def.key == KEY)?.written());
    let titles = if crate::console::current() == crate::console::Console::SeriesS { 1.0 } else { 2.0 };
    let own = named.unwrap_or(titles);
    larp_gpu::sun_shadows(Some(own), turned(turn_sets(), KEY, own));
}

/// C3LMB, for a run that compares: `LARP_SET_TURNS=<key>=<value>,...`, options that take effect at once, hold
/// these values while the cut `lmb` is on and their own while it is not (`Run-Bench -Windows -Cuts ...`), or by
/// `LARP_LMB_EVERY`'s turns, or in a trial's states with `set=1` (`larp_gpu::trial`).
///
/// C3LIGHT: or several such sets, parted by `|`: a trial's `set=2` is the second and so on, `set=0` none. The cuts and
/// `LARP_LMB_EVERY` turn the first on and off.
fn turns() {
    use larp_gpu::trial;
    /// The set asked for last, from 1; 0: none.
    static IN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static OWN: Mutex<Vec<(usize, Pick)>> = Mutex::new(Vec::new());
    let sets = turn_sets();
    if sets.is_empty() || QUEUED.load(Ordering::Acquire) {
        return;
    }
    // (A trial that does not name the set leaves it to `LARP_LMB_EVERY`, where the run has that: the cut alone would put
    // the first set in from the start.)
    let want = match trial::value(trial::Name::Set) {
        Some(set) => set as usize,
        None if trial::there() && !crate::lmb::by_time() => 0,
        None => usize::from(crate::lmb::turn()),
    };
    if want == IN.load(Ordering::Relaxed) {
        return;
    }
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let said = take_set(s, &mut OWN.lock().unwrap_or_else(|e| e.into_inner()), sets, want);
    tracing::info!(set = want, "settings: LARP_SET_TURNS' values take their turn: {said}");
    IN.store(want, Ordering::Relaxed);
    QUEUED.store(true, Ordering::Release);
}

/// C3LIGHT: puts set `want` of `sets` (from 1; 0: none) in the place of the one in force, all as one change, so that the
/// title resets its frame once: what that one changed and this one does not name goes back, then this one's values. `own`:
/// what the options changed so far had before any set. What is in force then, for the log.
fn take_set(s: &mut State, own: &mut Vec<(usize, Pick)>, sets: &[Set], want: usize) -> String {
    let set = want.checked_sub(1).and_then(|at| sets.get(at));
    if set.is_none() && want != 0 {
        tracing::warn!("settings: set {want} of LARP_SET_TURNS is asked for, which has {}: none is taken", sets.len());
    }
    let mut picks: Vec<(usize, Pick)> = Vec::new();
    for (key, text) in set.map_or(&[][..], |set| set.1.as_slice()) {
        match s.opts.iter().position(|o| o.def.key == key) {
            Some(i) if s.opts[i].env.is_none() && s.opts[i].turns() => match parse(s.opts[i].def, text) {
                Some(pick) => {
                    picks.retain(|p| p.0 != i);
                    picks.push((i, pick));
                }
                None => tracing::warn!("settings: LARP_SET_TURNS {key}={text} is not a value this option takes"),
            },
            // (A preset names what only the next start takes too.)
            Some(i) if presets::LEVELS.iter().any(|r| r.0 == s.opts[i].def.key) => {
                tracing::info!("settings: LARP_SET_TURNS: {key} stays as this run started with it");
            }
            _ => tracing::warn!("settings: LARP_SET_TURNS names {key}, which is no option this run can turn"),
        }
    }
    let (stay, back): (Vec<_>, Vec<_>) = own.drain(..).partition(|o| picks.iter().any(|p| p.0 == o.0));
    *own = stay;
    for &(i, _) in &picks {
        if own.iter().all(|o| o.0 != i) {
            own.push((i, s.opts[i].running));
        }
    }
    for (i, pick) in back.into_iter().chain(picks) {
        // (Not one that has it already, from the set before.)
        if s.opts[i].running != pick {
            s.opts[i].turn(pick);
        }
    }
    set.map_or_else(|| format!("none of {}", sets.len()), |set| format!("set {want} of {}: {}", sets.len(), set.0))
}

/// C3LIVE: an option set for this run alone while it runs, at once or at the title's next frame reset; the file and the menu's
/// own choice stay as they are. What was set, in words. (Asked by a program that tests: docs/topics/live.md "Switches while it runs".)
#[cfg(feature = "monitors")]
pub fn set_now(key: &str, value: &str) -> Result<String, String> {
    let mut guard = state();
    let s = guard.as_mut().ok_or("the settings are not read yet")?;
    let i = s.opts.iter().position(|o| o.def.key == key).ok_or_else(|| format!("no option {key} (`setting` alone lists them)"))?;
    let live = s.live;
    let o = &mut s.opts[i];
    if let When::Start(why) = o.when(live) {
        return Err(format!("{key} takes effect at a start alone ({why}): start with LARP_SET={key}={value}"));
    }
    let pick = parse(o.def, value).ok_or_else(|| format!("{key}: {value} is none of {}", choices(o)))?;
    // (What the environment fixed is ours to change here.)
    o.env = None;
    o.turn(pick);
    let said = format!("{key}={}", o.text(pick));
    if o.def.target.in_block() {
        QUEUED.store(true, Ordering::Release);
    }
    drop(guard);
    tracing::info!("settings: {said}, asked while the game runs, for this run alone");
    Ok(said)
}

#[cfg(feature = "monitors")]
fn choices(o: &Opt) -> String {
    o.def.choices.iter().map(|c| c.text).collect::<Vec<_>>().join("|")
}

/// C3LIVE: every option a line: `key=value now|start choices`.
#[cfg(feature = "monitors")]
pub fn options_now() -> String {
    let guard = state();
    let Some(s) = guard.as_ref() else { return String::new() };
    let line = |o: &Opt| {
        let at = if matches!(o.when(s.live), When::Start(_)) { "start" } else { "now" };
        let value = o.env.as_ref().map_or_else(|| o.text(o.queued.unwrap_or(o.running)), |e| e.0.clone());
        format!("{}={value} {at} {}", o.def.key, choices(o))
    };
    s.opts.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// At the entry of `frame_settings_mgr_update(manager)`, in a diagnostics
/// build: counted.
///
/// # Safety
/// `manager` must be the title's settings manager.
#[cfg(feature = "diagnostics")]
pub unsafe fn updating(manager: usize) {
    // SAFETY: the caller's.
    unsafe { count::entered(manager) };
}

/// At the entry of `frame_settings_mgr_needs_update(manager)`: a change
/// waiting to take effect in this run goes to the manager's set in a copy
/// of its current block, unless the manager holds a pending or a
/// restart-pending block of its own (then at a later frame).
///
/// The place is the title's: the manager's update is a node of a job
/// graph the title begins every frame, and this function is the node's
/// condition. With the settings file idle and nothing pending it answers
/// no and the update is not entered, which is every frame of the world;
/// the update itself is no place to hand a change over. The condition is
/// asked every frame, after the frame before's run of the graph was waited
/// for and before this one's update can be queued, so the set races with
/// no update, and its answer then has the pending flag the set raised:
/// the update commits the change in the same frame. A change of the
/// restart list needs no update (`larp_game::settings::When::Reset`).
///
/// # Safety
/// `manager` must be the title's settings manager, at the entry of its
/// update's condition.
pub unsafe fn asking(manager: usize) {
    #[cfg(feature = "diagnostics")]
    count::asked();
    crate::lmb::frame(); // C3LMB
    turns();
    // SAFETY: the caller's.
    unsafe { reset_after(manager) };
    if !QUEUED.load(Ordering::Acquire) {
        return;
    }
    #[cfg(feature = "diagnostics")]
    count::waiting();
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return };
    let Some(m) = s.manager else { return };
    // SAFETY: the manager's flag bytes (the caller; offsets of the table).
    let busy = unsafe {
        ((manager + m.pending_flag_at) as *const u8).read() != 0
            || ((manager + m.restart_flag_at) as *const u8).read() != 0
    };
    if busy {
        #[cfg(feature = "diagnostics")]
        count::held();
        return;
    }
    // Aligned as the title's own blocks; a copy the title only reads.
    let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
    let block = copy.as_mut_ptr().cast::<u8>();
    // SAFETY: the manager's current block, BLOCK_SIZE bytes; written only
    // on this thread (by the apply).
    unsafe {
        std::ptr::copy_nonoverlapping((manager + m.current_at) as *const u8, block, BLOCK_SIZE)
    };
    let mut given = Vec::new();
    let mut resets = false;
    for o in &mut s.opts {
        let Some(pick) = o.queued.take() else {
            continue;
        };
        o.running = pick;
        if o.def.target.in_block()
            && let Some(v) = pick.map(|i| o.def.choices[i].value).or(o.ours()).or(o.title)
        {
            if o.def.key == "bvh_quality" {
                // SAFETY: our copy of the current block.
                let old = unsafe { get(block, o.def.target) };
                #[cfg(feature = "monitors")]
                tracing::info!(?old, new = v, ?pick, "C3HUNT BVH setting");
                // C3HUNT: skip the extra reset when two presets use the same structure pool.
                if old == Some(v) {
                    continue;
                }
            }
            // SAFETY: our copy, BLOCK_SIZE bytes.
            unsafe { put(block, o.def.target, v) };
            resets |= READ_AT_RESET.contains(&o.def.key);
            given.push(format!("{}={}", o.def.key, o.number(v)));
        }
    }
    QUEUED.store(false, Ordering::Release);
    drop(guard);
    if given.is_empty() {
        return;
    }
    // SAFETY: the manager's vtable and its set slot (the table); the set
    // reads the copy (frame_settings_copy into its pending block) and does
    // not keep it.
    let changed = unsafe {
        let vtable = *(manager as *const usize);
        let set: extern "system" fn(usize, usize) -> u8 =
            std::mem::transmute(*((vtable + m.set_slot) as *const usize));
        set(manager, block as usize)
    };
    // (Not if the title resets its frame for the same change, an option of its own list being among them: that one reads it.)
    // SAFETY: the manager's flag byte, as above.
    if resets && changed & 1 != 0 && unsafe { ((manager + m.restart_flag_at) as *const u8).read() } == 0 {
        RESET_AFTER.store(true, Ordering::Release);
    }
    #[cfg(feature = "diagnostics")]
    count::given(changed & 1 != 0);
    println!(
        "settings       given at once to the title's settings manager ({}): {}{}",
        thread(),
        given.join(", "),
        if changed & 1 != 0 {
            ""
        } else {
            "; it took no change"
        }
    );
    drop(copy);
}

/// C3LIGHT: an option the title reads only at its frame reset was given: once it is committed, the reset is asked for.
static RESET_AFTER: AtomicBool = AtomicBool::new(false);

/// C3LIGHT: asks for the frame reset of an option given before ([`RESET_AFTER`]), at the first frame whose settings hold it.
///
/// # Safety
/// As [`asking`].
unsafe fn reset_after(manager: usize) {
    if !RESET_AFTER.load(Ordering::Acquire) {
        return;
    }
    let Some(m) = state().as_ref().and_then(|s| s.manager) else { return };
    // SAFETY: the manager's flag byte (the caller; offsets of the table).
    if unsafe { ((manager + m.pending_flag_at) as *const u8).read() } == 0 {
        RESET_AFTER.store(false, Ordering::Relaxed);
        larp_gpu::dlss::ask_reset();
    }
}

/// The calling thread, for the log.
fn thread() -> String {
    // SAFETY: a plain query.
    let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    format!("thread {id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C3LAMP: every level of the lamps' ray-traced shadows is taken from the file, by its text or number.
    #[test]
    fn the_lamps_shadow_levels_are_taken() {
        let lamps = SETTINGS.iter().find(|s| s.key == "rt_local_shadows").unwrap();
        for (text, i) in [("low", 0), ("medium", 1), ("High", 2), ("ultra", 3), ("2", 2)] {
            assert_eq!(parse(lamps, text), Some(Some(i)), "{text}");
        }
        assert_eq!((parse(lamps, "default"), parse(lamps, "off")), (Some(None), None));
    }

    /// C3LIGHT: with nothing asked for, bounced light stays at the title's own level; a level picked is written as picked.
    #[test]
    fn c3light_bounced_light_is_the_title_s_unless_asked_otherwise() {
        let def = SETTINGS.iter().find(|s| s.key == "global_illumination_quality").unwrap();
        let with = |running| Opt { def, wanted: running, running, queued: None, title: Some(1.0), env: None };
        assert_eq!((with(None).written(), with(Some(1)).written(), with(Some(3)).written()), (None, Some(1.0), Some(3.0)));
    }

    /// C3LIGHT: with nothing asked for, the lamps' shadows go by rays; a level picked is written as picked.
    #[test]
    fn c3light_the_lamps_shadows_go_by_rays_unless_asked_otherwise() {
        let def = SETTINGS.iter().find(|s| s.key == "rt_local_shadows").unwrap();
        let with = |running| Opt { def, wanted: running, running, queued: None, title: Some(0.0), env: None };
        assert_eq!((with(None).written(), with(Some(0)).written(), with(Some(3)).written()), (Some(2.0), Some(0.0), Some(3.0)));
    }

    /// C3LIGHT: the sets of `LARP_SET_TURNS` part at `|`; one left empty keeps its place, and nothing named is no set.
    #[test]
    fn the_sets_part_at_a_bar() {
        let named = |text: &str| -> Vec<String> {
            let set = |set: &Set| set.1.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
            sets(text).iter().map(set).collect()
        };
        assert_eq!(named("lod_scale=1, tree_quality = high"), ["lod_scale=1 tree_quality=high"], "one set");
        let four = "lod_scale=1| tree_quality=low;lod_scale=2 ||grass_lod=1";
        assert_eq!(named(four), ["lod_scale=1", "tree_quality=low lod_scale=2", "", "grass_lod=1"]);
        assert_eq!(sets(four)[1].0, "tree_quality=low;lod_scale=2", "its words, for the log");
        assert!(sets("").is_empty() && sets(" | ").is_empty());
        let presets = sets("preset=Potato,lod_scale=1|preset=Series X");
        assert!(presets.iter().all(|set| set.1.len() == presets::LEVELS.len()));
        // The sun's level the pipelines are made ahead for.
        let sun = |text: &str| turned(&sets(text), "directional_shadow_quality", 2.0);
        assert_eq!(sun("preset=Series X|preset=Potato"), Some(0.0), "the first that is not the run's own");
        assert_eq!((sun("lod_scale=1"), sun("directional_shadow_quality=high")), (None, None));
    }

    /// C3CH3: a run may ask for an object distance the menu does not offer; other kinds of options take none.
    #[test]
    fn a_run_may_go_beyond_the_menus_scales() {
        let of = |key: &str| SETTINGS.iter().find(|s| s.key == key).unwrap();
        let distance = of("lod_scale");
        assert_eq!((parse(distance, "4"), parse(distance, "8")), (Some(Some(6)), None));
        let taken = ["8", "6.5", "16", "16.5", "0", "-1", "inf", "NaN", "far"].map(|v| beyond(distance, v));
        assert_eq!(taken, [Some(8.0), Some(6.5), Some(16.0), None, None, None, None, None, None]);
        assert_eq!(beyond(of("rt_local_shadows"), "1.5"), None);
    }
}
