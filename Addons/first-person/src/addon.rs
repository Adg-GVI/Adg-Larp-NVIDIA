//! C3MENU3: first person and driving as an add-on of the layer (docs/topics/addons.md, fpv.md): put in at the start,
//! its pixels laid over the frames, the keyboard's pedals routed through its gearbox, and its page in the F10 menu with
//! the main switches of `fpv.ini`. The pads and keys go through it in larp's input (`vinput::gameinput`).

use std::sync::atomic::{AtomicUsize, Ordering};

use larp_addon::{About, Addon, BUILD_1_0_2_1, Cap, Control, Icon, Info, Opens, Press, Row, Title, Tone};

use crate::config::{self, Config, SpeedoLayout, SpeedoUnits, key};
use crate::{input, mirrors, overlay_menu};

static INFO: Info = Info {
    id: "first-person",
    name: "First person and driving",
    line: "First person, a driving camera, mirrors, gauges and manual gears",
    about: "Villain-FPV 1.4.0 built in: first person as the camera key's next step, a camera that leans and looks ahead in a \
            vehicle, mirrors and sun visors you can move, a speedometer, and a manual gearbox. Its own menu has every \
            setting.",
    icon: Icon::Eye,
    on: true,
    env: Some("VICTORY_FPV"),
    live: false,
    builds: &[BUILD_1_0_2_1],
};

/// The parts that are in, and of how many (0: not put in).
static IN: AtomicUsize = AtomicUsize::new(0);
static OF: AtomicUsize = AtomicUsize::new(0);

/// What of the parts found its place, from [`crate::install`].
pub(crate) fn note_parts(found: usize, of: usize) {
    IN.store(found, Ordering::Relaxed);
    OF.store(of, Ordering::Relaxed);
}

pub struct FirstPerson;

/// The page's rows, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    OwnMenu,
    FirstPerson,
    DriveCamera,
    Phone,
    Mirrors,
    Gauge,
    Units,
    Gears,
    GearsAtStart,
    GearKeys,
}

const LINES: [Line; 10] = [
    Line::OwnMenu,
    Line::FirstPerson,
    Line::DriveCamera,
    Line::Phone,
    Line::Mirrors,
    Line::Gauge,
    Line::Units,
    Line::Gears,
    Line::GearsAtStart,
    Line::GearKeys,
];

const LAYOUTS: [SpeedoLayout; 6] =
    [SpeedoLayout::Dial, SpeedoLayout::Forza, SpeedoLayout::Nfs, SpeedoLayout::Man6, SpeedoLayout::Gear, SpeedoLayout::Off];
const UNITS: [(SpeedoUnits, &str); 3] = [(SpeedoUnits::Mph, "mph"), (SpeedoUnits::Kmh, "km/h"), (SpeedoUnits::Off, "Off")];

/// The place of `now` in `all` after `press`; `None`: the press is not for a choice.
fn step(now: usize, count: usize, press: Press) -> Option<usize> {
    match press {
        Press::Do | Press::More => Some((now + 1) % count),
        Press::Less => Some((now + count - 1) % count),
        Press::Pick(i) => (i < count).then_some(i),
        Press::To(_) => None,
    }
}

impl Line {
    /// The switch it shows, if it is one.
    fn switch(self, c: &mut Config) -> Option<&mut bool> {
        match self {
            Line::FirstPerson => Some(&mut c.first_person),
            Line::DriveCamera => Some(&mut c.drivecam_enabled),
            Line::Phone => Some(&mut c.phone_focus),
            Line::Gears => Some(&mut c.manual_enabled),
            Line::GearsAtStart => Some(&mut c.manual_start_on),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Line::OwnMenu => "Open its own menu",
            Line::FirstPerson => "First person",
            Line::DriveCamera => "Driving camera",
            Line::Phone => "Phone calls without the blur",
            Line::Mirrors => "Mirrors and sun visors",
            Line::Gauge => "Gauge",
            Line::Units => "Speed in",
            Line::Gears => "Manual gears",
            Line::GearsAtStart => "In manual from the start",
            Line::GearKeys => "Gears up, down, clutch",
        }
    }

    fn section(self) -> Option<&'static str> {
        match self {
            Line::FirstPerson => Some("Camera"),
            Line::Mirrors => Some("In a vehicle"),
            Line::Gears => Some("Gearbox"),
            _ => None,
        }
    }

    fn about(self, c: &Config) -> String {
        match self {
            Line::OwnMenu => "Leaves this menu and opens Villain-FPV's own, with every setting: seats, field of view, exposure, \
                              mirrors, the gauges' place and colours, keys."
                .into(),
            Line::FirstPerson => "First person as the next step of the camera key (V, or View on a pad), on foot and in a vehicle.".into(),
            Line::DriveCamera => {
                "In first person in a vehicle the head leans, looks into the turn and feels braking and bumps. V or View held for \
                 half a second turns it on and off as you drive."
                    .into()
            }
            Line::Phone => "Keeps the picture sharp while a call is on the phone in first person.".into(),
            Line::Mirrors => {
                "Mirrors are aimed and sun visors turned in its own menu, sitting in the vehicle; each kind of vehicle keeps its own. \
                 Reset puts this vehicle's back."
                    .into()
            }
            Line::Gauge => "The speedometer's kind. 0 on the keyboard, or D-pad down with B, goes to the next as you drive.".into(),
            Line::Units => "What the gauge counts in. Off shows no gauge.".into(),
            Line::Gears => format!(
                "A manual gearbox: park, reverse and every gear, with a clutch. {} on the keyboard, or B with X on a pad, goes \
                 between automatic and manual as you drive.",
                key::name(c.manual_key_toggle)
            ),
            Line::GearsAtStart => "Every vehicle starts in manual instead of automatic.".into(),
            Line::GearKeys => format!(
                "On a pad {}, {} and {}. Another key can be set in its own menu.",
                config::button_name(c.manual_up),
                config::button_name(c.manual_down),
                config::button_name(c.manual_clutch)
            ),
        }
    }

    fn control(self, c: &mut Config) -> Control {
        if let Some(on) = self.switch(c) {
            return Control::Switch(*on);
        }
        let cap = |vk: u8| Cap::Key(key::name(vk));
        match self {
            Line::OwnMenu => Control::Button("Open".into()),
            Line::Mirrors => match mirrors::live_status() {
                Some(s) if s.has_saved => Control::Button("Reset".into()),
                Some(_) => Control::Text("As they came".into(), Tone::Dim),
                None => Control::Text("Not in a vehicle".into(), Tone::Dim),
            },
            Line::Gauge => Control::Choice {
                text: c.speedometer_layout.display_name().into(),
                at: LAYOUTS.iter().position(|&l| l == c.speedometer_layout).unwrap_or(0),
                count: LAYOUTS.len(),
            },
            Line::Units => {
                let at = UNITS.iter().position(|u| u.0 == c.speedometer).unwrap_or(0);
                Control::Choice { text: UNITS[at].1.into(), at, count: UNITS.len() }
            }
            Line::GearKeys => {
                Control::Keys { caps: vec![cap(c.manual_key_up), cap(c.manual_key_down), cap(c.manual_key_clutch)], waiting: false }
            }
            _ => Control::None,
        }
    }
}

impl Addon for FirstPerson {
    fn info(&self) -> &'static Info {
        &INFO
    }

    unsafe fn install(&self, title: &Title<'_>) -> Result<(), String> {
        // (Its pads and keys come through our input: `larp` there means none would.)
        if std::env::var("VICTORY_INPUT").is_ok_and(|v| v.trim().eq_ignore_ascii_case("larp")) {
            return Err("it needs our own input, and VICTORY_INPUT=larp chose larp's".into());
        }
        // SAFETY: the caller's promise.
        unsafe { crate::install(title.base, title.title_data) };
        larp_controls::pedals::set_route(crate::route_keys);
        larp_gpu::overlay::canvas::set_source(|width, height, show| {
            crate::draw(width, height, &mut |frame, nits| {
                let [x0, y0, x1, y1] = frame.drawn;
                show(larp_gpu::overlay::canvas::Canvas {
                    at: [frame.x + x0, frame.y + y0],
                    size: [x1.saturating_sub(x0), y1.saturating_sub(y0)],
                    from: [x0, y0],
                    stride: frame.w,
                    rgba: frame.rgba,
                    changed: frame.changed,
                    nits,
                });
            });
        });
        Ok(())
    }

    fn parts(&self) -> Option<String> {
        Some(format!("{} of {} parts", IN.load(Ordering::Relaxed), OF.load(Ordering::Relaxed)))
    }

    fn status(&self) -> Option<(String, Tone)> {
        let (found, of) = (IN.load(Ordering::Relaxed), OF.load(Ordering::Relaxed));
        match of {
            0 => None,
            _ if found < of => Some((format!("{} of its {of} parts missing", of - found), Tone::Bad)),
            _ => Some(("In the game".into(), Tone::Good)),
        }
    }

    fn button(&self) -> (&'static str, Option<usize>) {
        ("Open menu", LINES.iter().position(|&l| l == Line::OwnMenu))
    }

    fn opens(&self) -> Option<Opens> {
        let c = config::snapshot();
        // The menu's button counts while the "hands off" one is held.
        let pad = [c.manual_hands_off, c.menu_button].map(overlay_menu::pad_key);
        Some(Opens {
            key: (c.menu_key != 0).then_some(c.menu_key),
            default: key::F9,
            pad: pad.into_iter().collect::<Option<Vec<_>>>().unwrap_or_default().into_iter().map(Cap::Pad).collect(),
            ..Opens::default()
        })
    }

    fn set_key(&self, key: u8) -> Result<(), String> {
        if !overlay_menu::is_bindable_vk(key) {
            return Err("its menu cannot have that key".into());
        }
        let c = config::snapshot();
        let gears = [c.manual_key_up, c.manual_key_down, c.manual_key_clutch, c.manual_key_toggle];
        if gears.contains(&key) || [c.manual_key_hud_cycle, c.repair_key, c.visor_key].contains(&key) {
            return Err(format!("{} does something else of its own", key::name(key)));
        }
        config::update_live(|c| c.menu_key = key, true);
        Ok(())
    }

    fn rows(&self) -> Vec<(Row, About)> {
        let ready = crate::installed();
        let mut c = config::snapshot();
        let row = |line: Line| {
            let sub = if line == Line::OwnMenu && !ready { "Not in this run" } else { "" };
            (
                Row {
                    section: line.section().map(Into::into),
                    label: line.label().into(),
                    sub: sub.into(),
                    icon: (line == Line::OwnMenu).then_some(Icon::Eye),
                    control: line.control(&mut c),
                    off: !ready,
                    ..Row::default()
                },
                About { title: line.label().into(), text: line.about(&c), ..About::default() },
            )
        };
        LINES.map(row).into()
    }

    fn press(&self, row: usize, press: Press) -> Option<String> {
        let line = *LINES.get(row)?;
        if !crate::installed() {
            return Some("Not in this run: switch it on and start the game again.".into());
        }
        let mut c = config::snapshot();
        if line.switch(&mut c).is_some() {
            if matches!(press, Press::Do | Press::Less | Press::More) {
                config::update_live(|c| line.switch(c).into_iter().for_each(|on| *on = !*on), true);
            }
            return None;
        }
        match line {
            Line::OwnMenu if press == Press::Do => {
                if !larp_controls::world() {
                    return Some("It opens in play: enter the game first.".into());
                }
                input::open_menu();
                larp_addon::close_menu();
            }
            Line::Mirrors if press == Press::Do && mirrors::live_status().is_some_and(|s| s.has_saved) => {
                mirrors::reset_current();
                return Some("This vehicle's mirrors and visors are as they came.".into());
            }
            Line::Gauge => {
                let now = LAYOUTS.iter().position(|&l| l == c.speedometer_layout).unwrap_or(0);
                if let Some(to) = step(now, LAYOUTS.len(), press) {
                    config::update_live(|c| c.speedometer_layout = LAYOUTS[to], true);
                }
            }
            Line::Units => {
                let now = UNITS.iter().position(|u| u.0 == c.speedometer).unwrap_or(0);
                if let Some(to) = step(now, UNITS.len(), press) {
                    config::update_live(|c| c.speedometer = UNITS[to].0, true);
                }
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Run by `every_hook_finds_its_place_in_the_title`, which has it installed: a press changes the settings at once and
    /// writes `fpv.ini`.
    pub(crate) fn the_page_changes_the_settings_and_the_file(ini: &std::path::Path) {
        let page = FirstPerson;
        let at = |line: Line| LINES.iter().position(|&l| l == line).unwrap();
        let shown = |line: Line| page.rows()[at(line)].0.control.clone();
        let written = || std::fs::read_to_string(ini).unwrap();
        assert_eq!(shown(Line::FirstPerson), Control::Switch(true));
        assert_eq!(page.press(at(Line::FirstPerson), Press::Do), None);
        assert_eq!(shown(Line::FirstPerson), Control::Switch(false));
        assert!(!config::snapshot().first_person);
        let first = Config::parse(&written());
        assert!(!first.first_person && first.drivecam_enabled);
        page.press(at(Line::FirstPerson), Press::More);
        assert!(config::snapshot().first_person);
        page.press(at(Line::Gauge), Press::Less);
        page.press(at(Line::Units), Press::Pick(1));
        assert_eq!(shown(Line::Gauge), Control::Choice { text: "Off".into(), at: 5, count: 6 });
        let c = Config::parse(&written());
        assert_eq!((c.speedometer_layout, c.speedometer), (SpeedoLayout::Off, SpeedoUnits::Kmh));
        page.press(at(Line::Gauge), Press::Do);
        assert_eq!(config::snapshot().speedometer_layout, SpeedoLayout::Dial, "round the end");
        assert_eq!(page.status().map(|s| s.1), Some(Tone::Good));
        assert!(page.rows().iter().all(|(r, a)| !r.off && !a.text.is_empty()));
        assert_eq!(page.press(LINES.len(), Press::Do), None, "no such row");
        // The pad's way to its menu is the two buttons of the file, or none.
        use crate::manual_gearbox::pad;
        use larp_addon::PadKey;
        let opens = |held, button| {
            config::update_live(|c| (c.manual_hands_off, c.menu_button) = (held, button), false);
            page.opens().unwrap().pad
        };
        assert_eq!(opens(pad::VIEW, pad::LS), [Cap::Pad(PadKey::View), Cap::Pad(PadKey::Ls)]);
        assert_eq!((opens(pad::DOWN, 0), opens(0, pad::RB)), (vec![], vec![]));
        assert_eq!(opens(pad::DOWN, pad::RB), [Cap::Pad(PadKey::Down), Cap::Pad(PadKey::Rb)]);
    }
}
