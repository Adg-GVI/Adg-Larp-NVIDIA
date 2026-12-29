//! C3MENU3: what stands on the menu: the rows of the tab shown, in the order `adjust_selected` counts them, the
//! palette, the keys (docs/topics/ui.md "The first-person menu"). Read from the settings and from the game, nothing done.

use larp_ui::Color;
use larp_ui::menu::side::{Aim, Palette, View};
use larp_ui::menu::{Cap, Control, Device, Hint, PadKey, Row, Tone};

use super::*;
use crate::config::{SpeedoUnits, key};
use crate::mirrors::{BoneKind, BoneStatus, LiveStatus, MirrorAdjust, SeatRole};

/// What the rows show of the game itself.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Live {
    /// The vehicle Jason sits in, its class and its model.
    pub(super) seat: Option<(VehicleClass, u32)>,
    /// That model's own seat offset, forward and up, where one is saved.
    pub(super) eyes: Option<(f32, f32)>,
    pub(super) repaired: bool,
    pub(super) manual: bool,
    pub(super) mirrors: Option<LiveStatus>,
}

impl Live {
    pub(super) fn now() -> Live {
        let seat = drivecam::current_vehicle_seat();
        Live {
            seat,
            eyes: seat.and_then(|(_, model)| drivecam::vehicle_eye_override(model)),
            repaired: crate::fov::repaired_recently(),
            manual: manual_gearbox::is_manual(),
            mirrors: crate::mirrors::live_status(),
        }
    }
}

const OUTSIDE: &str = "Enter a vehicle";

fn row(label: &str, control: Control) -> Row {
    Row { label: label.into(), control, ..Row::default() }
}

/// The first row of a section; without a name only a gap comes before it.
fn first(section: &str, row: Row) -> Row {
    Row { section: Some(section.into()), ..row }
}

fn slider(text: String, share: f32) -> Control {
    Control::Slider { text, share: share.clamp(0.0, 1.0) }
}

/// One of the values named, the `at`th now.
fn choice(names: &[&str], at: usize) -> Control {
    Control::Choice { text: names[at].into(), at, count: names.len() }
}

fn button(word: &str) -> Control {
    Control::Button(word.into())
}

fn told(text: &str) -> Control {
    Control::Text(text.into(), Tone::Plain)
}

/// A row for a vehicle, with none there.
fn outside(label: &str) -> Row {
    Row { off: true, ..row(label, told(OUTSIDE)) }
}

/// With its sign, a real minus; zero has none.
fn signed(v: f32, digits: usize, unit: &str) -> String {
    if v.abs() < 0.5 * 0.1f32.powi(digits as i32) {
        return format!("{:.digits$}{unit}", 0.0);
    }
    format!("{v:+.digits$}{unit}").replace('-', "−")
}

/// A key as its cap says it.
fn key_name(vk: u8) -> String {
    match vk {
        VK_LEFT => "←".into(),
        VK_UP => "↑".into(),
        VK_RIGHT => "→".into(),
        VK_DOWN => "↓".into(),
        key::BACKTICK => "`".into(),
        key::PGUP => "Page Up".into(),
        key::PGDN => "Page Down".into(),
        0x2C => "Print Screen".into(),
        0x90 => "Num Lock".into(),
        0x91 => "Scroll Lock".into(),
        _ => {
            let name = key::name(vk);
            match name.strip_prefix("NUM") {
                Some(of) => format!("Num {of}"),
                None if name.len() > 1 && name.bytes().all(|b| b.is_ascii_uppercase()) => {
                    name[..1].to_owned() + &name[1..].to_lowercase()
                }
                None => name,
            }
        }
    }
}

/// A pad's button as `config::button_name` knows them.
pub(crate) fn pad_key(button: u32) -> Option<PadKey> {
    Some(match button {
        pad::A => PadKey::A,
        pad::B => PadKey::B,
        pad::X => PadKey::X,
        pad::Y => PadKey::Y,
        pad::LB => PadKey::Lb,
        pad::RB => PadKey::Rb,
        pad::LS => PadKey::Ls,
        pad::RS => PadKey::Rs,
        pad::UP => PadKey::Up,
        pad::DOWN => PadKey::Down,
        pad::LEFT => PadKey::Left,
        pad::RIGHT => PadKey::Right,
        pad::VIEW => PadKey::View,
        _ => return None,
    })
}

/// The key that does something, or the wait for one.
fn key_row(label: &str, vk: u8, waiting: bool) -> Row {
    let caps = if vk == 0 { Vec::new() } else { vec![Cap::Key(key_name(vk))] };
    row(label, Control::Keys { caps, waiting })
}

/// The pad's button that does it while `held` is held.
fn pad_row(label: &str, held: u32, button: u32, waiting: bool) -> Row {
    let caps = [held, button].into_iter().filter_map(pad_key).map(Cap::Pad).collect();
    let control = if button == 0 && !waiting {
        Control::Choice { text: "Off".into(), at: 0, count: 0 }
    } else {
        Control::Keys { caps, waiting }
    };
    Row { steps: true, ..row(label, control) }
}

/// The menu as it stands.
pub(super) fn view(st: &MenuState, cfg: &Config, dc: &DriveCamConfig, live: &Live, device: Device) -> View {
    let rows = match st.tab {
        Tab::Hud => gauge(st, cfg),
        Tab::Colors => colors(st, cfg),
        Tab::Shifting => shifting(cfg, live),
        Tab::CamFov => camera(cfg, dc),
        Tab::Seats => vehicle(st, cfg, dc, live),
        Tab::Mirrors => mirrors(st, cfg, live),
    };
    let off = cfg.speedometer_layout == SpeedoLayout::Off;
    View {
        name: "First person".into(),
        tag: format!("AND DRIVING · VILLAIN-FPV {}", crate::VERSION),
        chip: Some(if off { ("Gauge off".into(), Tone::Dim) } else { ("Live preview".into(), Tone::Good) }),
        tabs: TABS.map(|t| t.label().to_owned()).to_vec(),
        tab: st.tab as usize,
        hints: hints(st, rows.get(st.selected), device),
        rows,
        cursor: st.selected,
        palette: (st.tab == Tab::Colors).then(|| palette(palette_zone(st), cfg)),
        note: if st.tab == Tab::Mirrors {
            "The mirrors show the reflections as the game renders them.".into()
        } else {
            String::new()
        },
        device,
    }
}

fn gauge(st: &MenuState, cfg: &Config) -> Vec<Row> {
    let layouts = [
        SpeedoLayout::Dial,
        SpeedoLayout::Forza,
        SpeedoLayout::Nfs,
        SpeedoLayout::Man6,
        SpeedoLayout::Gear,
        SpeedoLayout::Off,
    ];
    let layout = layouts.iter().position(|&l| l == cfg.speedometer_layout).unwrap_or(0);
    let units = match cfg.speedometer {
        SpeedoUnits::Mph => 0,
        SpeedoUnits::Kmh => 1,
        SpeedoUnits::Off => 2,
    };
    vec![
        first("Gauge", row("Layout", choice(&layouts.map(SpeedoLayout::display_name), layout))),
        row("Units", choice(&["mph", "km/h", "Off"], units)),
        row("Scale", slider(format!("{:.2}x", cfg.speedometer_scale), (cfg.speedometer_scale - 0.5) / 2.0)),
        row("Opacity", slider(format!("{:.0}%", cfg.speedometer_opacity * 100.0), (cfg.speedometer_opacity - 0.1) / 0.9)),
        row("Position, left to right", slider(format!("{:.0}%", cfg.speedometer_x), cfg.speedometer_x / 100.0)),
        row("Position, top to bottom", slider(format!("{:.0}%", cfg.speedometer_y), cfg.speedometer_y / 100.0)),
        row("Demo preview on foot", Control::Switch(cfg.speedometer_demo)),
        row(
            "HDR paper white",
            slider(format!("{:.0} nits", cfg.hdr_paper_white_nits), (cfg.hdr_paper_white_nits - 80.0) / 920.0),
        ),
        first("This menu", key_row("Key", cfg.menu_key, st.binding == Some(BindTarget::MenuKey))),
        pad_row("On the pad", cfg.manual_hands_off, cfg.menu_button, st.binding == Some(BindTarget::MenuPad)),
        first("", row("Reset the gauge", button("Reset"))),
    ]
}

/// A zone's colour by its name, if it has one, and its number.
fn color_name(rgb: Option<[u8; 3]>) -> String {
    let Some([r, g, b]) = rgb else { return "Default".into() };
    let name = find_preset_index(rgb).map_or("Custom", |i| COLOR_PRESETS[i].name);
    format!("{name} #{r:02X}{g:02X}{b:02X}")
}

fn colors(st: &MenuState, cfg: &Config) -> Vec<Row> {
    let mut rows = Vec::with_capacity(11);
    for zone in COLOR_ZONES {
        let set = zone.get(&cfg.dial_colors);
        let [r, g, b] = set.unwrap_or_else(|| zone.fallback_rgb());
        let control = Control::Choice { text: color_name(set), at: 0, count: 0 };
        let of = Row { swatch: Some(Color::rgb(r, g, b)), ..row(zone.label(), control) };
        rows.push(match zone {
            ColorZone::Low => first("Engine speed", of),
            ColorZone::Needle => first("On the gauge", of),
            _ => of,
        });
        if st.rgb_open == Some(zone) {
            for (name, v, color) in
                [("Red", r, Color::rgb(r, 0, 0)), ("Green", g, Color::rgb(0, g, 0)), ("Blue", b, Color::rgb(0, 0, b))]
            {
                let part = row(name, slider(v.to_string(), f32::from(v) / 255.0));
                rows.push(Row { under: true, swatch: Some(color), ..part });
            }
        }
    }
    rows.push(first("", row("Reset all colors", button("Reset"))));
    rows
}

fn palette(zone: ColorZone, cfg: &Config) -> Palette {
    Palette {
        title: zone.label().into(),
        colors: COLOR_PRESETS.iter().map(|p| (p.name.to_owned(), p.rgb.map(|[r, g, b]| Color::rgb(r, g, b)))).collect(),
        at: find_preset_index(zone.get(&cfg.dial_colors)),
    }
}

fn shifting(cfg: &Config, live: &Live) -> Vec<Row> {
    let input = match cfg.manual_input {
        InputMode::Auto => 0,
        InputMode::Gamepad => 1,
        InputMode::Keyboard => 2,
    };
    let guard = cfg.manual_over_rev_limit;
    let guard = if guard <= 0.0 {
        Row { badge: Some(("money shift".into(), Tone::Wait)), ..row("Over-rev guard", slider("Off".into(), 0.0)) }
    } else {
        row("Over-rev guard", slider(format!("{:.0}%", guard * 100.0), guard - 1.0))
    };
    let cut = cfg.manual_shift_throttle_cut_ms;
    vec![
        first("Gearbox", row("Gated shifting", Control::Switch(cfg.manual_enabled))),
        row("Mode now", choice(&["Automatic", "Manual"], usize::from(live.manual))),
        row("Start in manual", Control::Switch(cfg.manual_start_on)),
        row("Input", choice(&["Auto", "Gamepad", "Keyboard"], input)),
        row("Idle creep (1st, 2nd, R)", Control::Switch(cfg.manual_idle_creep)),
        row("Creep strength", slider(format!("{:.2}x", cfg.manual_creep_strength), (cfg.manual_creep_strength - 0.2) / 1.8)),
        first("Gear changes", row("Throttle cut on upshifts", Control::Switch(cfg.manual_shift_throttle_cut))),
        row("Throttle cut time", slider(format!("{cut} ms"), cut.saturating_sub(20) as f32 / 480.0)),
        row("Armed auto-clutch (LB)", Control::Switch(cfg.manual_auto_clutch_when_armed)),
        first("Engine", guard),
        row("Engine wear", Control::Switch(cfg.manual_engine_damage)),
        row(
            "Engine wear scale",
            slider(format!("{:.1}x", cfg.manual_engine_damage_scale), (cfg.manual_engine_damage_scale - 0.1) / 4.9),
        ),
        row("Engine stall (2nd and up)", Control::Switch(cfg.manual_stall_engine)),
    ]
}

fn camera(cfg: &Config, dc: &DriveCamConfig) -> Vec<Row> {
    let exposure = |v: f32| slider(signed(v, 1, " EV"), (v + 4.0) / 6.0);
    let view =
        |v: f32| if v <= 0.0 { slider("Default".into(), 0.0) } else { slider(format!("{v:.0}°"), (v - 60.0) / 70.0) };
    vec![
        first("First person", row("First person (4th view)", Control::Switch(cfg.first_person))),
        row("Phone focus fix", Control::Switch(cfg.phone_focus)),
        row("Distant LOD fix (high FOV)", Control::Switch(cfg.fov_lod_fix)),
        row("Vehicle entry forward fix", Control::Switch(cfg.vehicle_entry_forward)),
        first("Exposure in a vehicle", row("First person, base", exposure(cfg.fp_vehicle_exposure_ev))),
        row("At speed", exposure(cfg.fp_vehicle_speed_exposure_ev)),
        first("Driving camera", row("DriveCam enabled", Control::Switch(cfg.drivecam_enabled))),
        row("DriveCam active", Control::Switch(dc.drivecam_active)),
        row("Head jolt on shifts", Control::Switch(dc.shift_jolt_enabled)),
        row("Shift jolt scale", slider(format!("{:.1}x", dc.shift_jolt_scale), dc.shift_jolt_scale / 3.0)),
        row("Speed FOV boost", Control::Switch(dc.speed_fov_enabled)),
        row("Speed FOV max", slider(format!("{:.1}°", dc.speed_fov_deg), dc.speed_fov_deg / 15.0)),
        row("Brake FOV scale", slider(format!("{:.1}x", dc.brake_fov_scale), dc.brake_fov_scale / 2.0)),
        first("Field of view", row("Gameplay FOV override", Control::Switch(cfg.fov_enabled))),
        row("Third person, on foot", view(cfg.third_person_foot)),
        row("Third person, vehicle", view(cfg.third_person_vehicle)),
        row("First person, on foot", view(cfg.first_person_foot)),
        row("First person, vehicle", view(cfg.first_person_vehicle)),
    ]
}

fn vehicle(st: &MenuState, cfg: &Config, dc: &DriveCamConfig, live: &Live) -> Vec<Row> {
    let offset = |v: f32| slider(signed(v, 3, " m"), (v + 0.25) / 0.5);
    let repair = match live {
        Live { repaired: true, .. } => row("Repair this vehicle", Control::Text("Repaired".into(), Tone::Good)),
        Live { seat: Some(_), .. } => row("Repair this vehicle", button("Repair")),
        _ => outside("Repair this vehicle"),
    };
    let times = |v: f32| slider(format!("{v:.1}x"), v / 3.0);
    let mut rows = vec![
        first("Repair", repair),
        key_row("Key", cfg.repair_key, st.binding == Some(BindTarget::RepairKey)),
        pad_row("On the pad", cfg.manual_hands_off, cfg.repair_button, st.binding == Some(BindTarget::RepairPad)),
        first("Traffic", row("Traffic density", times(cfg.traffic_density))),
        row("Parked vehicle density", times(cfg.parked_density)),
    ];
    if let Some((class, model)) = live.seat.filter(|s| s.1 != 0) {
        let (forward, up) = live.eyes.unwrap_or_else(|| dc.eye_offset(class));
        let whose = if live.eyes.is_some() { ("saved", Tone::Good) } else { ("class", Tone::Dim) };
        let badge = Some((whose.0.to_owned(), whose.1));
        rows.push(first(&format!("This vehicle · {model:08X}"), Row { badge, ..row("Seat height", offset(up)) }));
        rows.push(row("Seat forward", offset(forward)));
        rows.push(row(
            "Clear this vehicle's own",
            if live.eyes.is_some() { button("Clear") } else { told("Uses its class") },
        ));
    } else {
        rows.push(first("This vehicle", outside("Seat height")));
        rows.push(outside("Seat forward"));
        rows.push(Row { off: true, ..row("Clear this vehicle's own", told("—")) });
    }
    let class = live.seat.map(|s| s.0);
    let by_class = [
        ("Car", dc.car_eye_up_m, dc.car_eye_fwd_m, class == Some(VehicleClass::Car)),
        ("Bike", dc.bike_eye_up_m, dc.bike_eye_fwd_m, class == Some(VehicleClass::Motorbike)),
        ("Quad", dc.quad_eye_up_m, dc.quad_eye_fwd_m, class == Some(VehicleClass::Quad)),
        ("Boat", dc.boat_eye_up_m, dc.boat_eye_fwd_m, class == Some(VehicleClass::Watercraft)),
        (
            "Aircraft",
            dc.aircraft_eye_up_m,
            dc.aircraft_eye_fwd_m,
            matches!(class, Some(VehicleClass::Plane | VehicleClass::Helicopter)),
        ),
    ];
    for (i, (name, up, forward, now)) in by_class.into_iter().enumerate() {
        for (what, v) in [("height", up), ("forward", forward)] {
            let badge = now.then(|| ("in use".to_owned(), Tone::Accent));
            let of = Row { badge, ..row(&format!("{name} seat {what}"), offset(v)) };
            rows.push(if i == 0 && what == "height" { first("Seats by class", of) } else { of });
        }
    }
    rows.push(first("", row("Reset all seat offsets", button("Reset"))));
    rows
}

fn mirrors(st: &MenuState, cfg: &Config, live: &Live) -> Vec<Row> {
    let live = live.mirrors;
    // What stands on a row about a part this vehicle's model does not let move, or does not have.
    let fixed = |kind: BoneKind| match live.map(|l| l.bones[kind as usize]) {
        Some(BoneStatus::Active) => None,
        Some(BoneStatus::Static) => Some("Does not move"),
        Some(BoneStatus::Missing) => Some("Not on this vehicle"),
        None => Some(OUTSIDE),
    };
    let visor = |label: &str, kind: BoneKind, down: bool, seat: SeatRole| {
        let badge = live.filter(|l| l.seat_role == seat).map(|_| ("your seat".to_owned(), Tone::Accent));
        match fixed(kind) {
            Some(why) => Row { off: true, badge, ..row(label, told(why)) },
            None => Row { badge, ..row(label, choice(&["Up", "Down"], usize::from(down))) },
        }
    };
    let adjust = live.map(|l| l.adjust).unwrap_or_default();
    let angle = if live.is_some() {
        row("Flip angle", slider(signed(adjust.visor_angle_deg, 0, "°"), (adjust.visor_angle_deg + 135.0) / 270.0))
    } else {
        outside("Flip angle")
    };
    let mut rows = vec![
        first(
            "Sun visors",
            visor("Driver's visor", BoneKind::VisorL, live.is_some_and(|l| l.visor_l_down), SeatRole::Driver),
        ),
        visor("Passenger's visor", BoneKind::VisorR, live.is_some_and(|l| l.visor_r_down), SeatRole::FrontPassenger),
        angle,
        key_row("Key for your visor", cfg.visor_key, st.binding == Some(BindTarget::VisorKey)),
        pad_row("On the pad", cfg.manual_hands_off, cfg.visor_button, st.binding == Some(BindTarget::VisorPad)),
    ];
    for (label, target) in
        [("Left mirror", AimMirror::Left), ("Right mirror", AimMirror::Right), ("Rearview mirror", AimMirror::Rear)]
    {
        let of = match fixed(target.bone_kind()) {
            Some(why) => Row { off: true, ..row(label, told(why)) },
            None => {
                let (yaw, pitch) = target.angles(adjust);
                Row {
                    sub: format!("Yaw {}, pitch {}", signed(yaw, 0, "°"), signed(pitch, 0, "°")),
                    ..row(label, button("Aim"))
                }
            }
        };
        rows.push(if target == AimMirror::Left { first("Mirrors", of) } else { of });
    }
    let own = live.is_some_and(|l| l.has_saved || l.visor_l_down || l.visor_r_down);
    let sub = live.map_or(String::new(), |l| format!("Vehicle {:08X}", l.model_hash));
    rows.push(first(
        "",
        Row { sub, ..row("Reset mirrors and visors", if own { button("Reset") } else { told("Default") }) },
    ));
    rows
}

fn hint(caps: Vec<Cap>, text: &str) -> Hint {
    Hint { caps, text: text.into() }
}

/// What the keys do now, by what the cursor is on.
fn hints(st: &MenuState, picked: Option<&Row>, device: Device) -> Vec<Hint> {
    let key = |name: &str| Cap::Key(name.into());
    let keyboard = device == Device::Keyboard;
    let of = |pad: PadKey, name: &str| if keyboard { key(name) } else { Cap::Pad(pad) };
    if st.binding.is_some() {
        let mut all = vec![hint(vec![key("Esc")], "No key")];
        if !keyboard {
            all.push(hint(vec![Cap::Pad(PadKey::B)], "Leave it as it is"));
        }
        return all;
    }
    let (moves, turns) = if keyboard {
        (vec![key("↑"), key("↓")], vec![key("←"), key("→")])
    } else {
        (vec![Cap::Pad(PadKey::UpDown)], vec![Cap::Pad(PadKey::LeftRight)])
    };
    let control = picked.map(|r| &r.control);
    let zone = st.tab == Tab::Colors && matches!(color_row_kind(st, st.selected), ColorRow::Zone(_));
    let steps = picked.is_some_and(|r| r.steps);
    let mut all = vec![hint(moves, "Move")];
    if steps || matches!(control, Some(Control::Choice { .. } | Control::Slider { .. } | Control::Switch(_))) {
        all.push(hint(turns, "Change"));
    }
    let word = match control {
        _ if zone && st.rgb_open.is_some() => Some("Close shades"),
        _ if zone => Some("Mix shades"),
        _ if steps || matches!(control, Some(Control::Keys { .. })) => Some("Bind"),
        Some(Control::Button(word)) => Some(word.as_str()),
        Some(Control::Choice { .. } | Control::Switch(_)) => Some("Select"),
        _ => None,
    };
    if let Some(word) = word {
        all.push(hint(vec![of(PadKey::A, "Enter")], word));
    }
    all.push(hint(vec![of(PadKey::B, "Esc")], if st.rgb_open.is_some() { "Back" } else { "Close" }));
    all
}

/// The panel while a mirror is aimed.
pub(super) fn aim(target: AimMirror, adjust: MirrorAdjust, device: Device) -> Aim {
    let (yaw, pitch) = target.angles(adjust);
    let key = |names: &[&str]| names.iter().map(|&n| Cap::Key(n.into())).collect::<Vec<_>>();
    let pads = |keys: &[PadKey]| keys.iter().map(|&k| Cap::Pad(k)).collect::<Vec<_>>();
    let of = |names: &[&str], keys: &[PadKey]| if device == Device::Keyboard { key(names) } else { pads(keys) };
    Aim {
        title: format!("Aiming the {}", target.label()),
        yaw,
        pitch,
        most: [35.0, 25.0],
        hints: vec![
            hint(of(&["W", "A", "S", "D"], &[PadKey::Ls]), "Aim"),
            hint(of(&["Mouse"], &[PadKey::Rs]), "Look"),
            hint(of(&["R"], &[PadKey::Y]), "Left or right"),
            hint(of(&["Q", "E"], &[PadKey::Lb, PadKey::Rb]), "Next mirror"),
            hint(of(&["Backspace"], &[PadKey::X]), "Reset"),
            hint(of(&["Enter"], &[PadKey::A]), "Save"),
        ],
        device,
    }
}
