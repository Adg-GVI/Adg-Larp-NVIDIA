//! The menu's rows, its mouse and its pictures (docs/topics/ui.md "The first-person menu").

use larp_ui::menu::side::{Drawn, Hot, View};
use larp_ui::menu::{Cap, Control, Device, Hot as On, Row, Scene};
use larp_ui::{Draw, Rect};

use super::rows::{Live, aim, view};
use super::screen::{Mouse, Screen};
use super::*;
use crate::mirrors::{BoneStatus, LiveStatus, MirrorAdjust, SeatRole};

/// Every row of every tab, in the order `adjust_selected` counts them; a zone's shades come under it.
const ROWS: [&[&str]; 6] = [
    &[
        "Layout",
        "Units",
        "Scale",
        "Opacity",
        "Position, left to right",
        "Position, top to bottom",
        "Demo preview on foot",
        "HDR paper white",
        "Key",
        "On the pad",
        "Reset the gauge",
    ],
    &["Low RPM", "Mid RPM", "Redline", "Needle", "Gear text", "NOS bar", "Fuel or charge", "Reset all colors"],
    &[
        "Gated shifting",
        "Mode now",
        "Start in manual",
        "Input",
        "Idle creep (1st, 2nd, R)",
        "Creep strength",
        "Throttle cut on upshifts",
        "Throttle cut time",
        "Armed auto-clutch (LB)",
        "Over-rev guard",
        "Engine wear",
        "Engine wear scale",
        "Engine stall (2nd and up)",
    ],
    &[
        "First person (4th view)",
        "Phone focus fix",
        "Distant LOD fix (high FOV)",
        "Vehicle entry forward fix",
        "First person, base",
        "At speed",
        "DriveCam enabled",
        "DriveCam active",
        "Head jolt on shifts",
        "Shift jolt scale",
        "Speed FOV boost",
        "Speed FOV max",
        "Brake FOV scale",
        "Gameplay FOV override",
        "Third person, on foot",
        "Third person, vehicle",
        "First person, on foot",
        "First person, vehicle",
    ],
    &[
        "Repair this vehicle",
        "Key",
        "On the pad",
        "Traffic density",
        "Parked vehicle density",
        "Seat height",
        "Seat forward",
        "Clear this vehicle's own",
        "Car seat height",
        "Car seat forward",
        "Bike seat height",
        "Bike seat forward",
        "Quad seat height",
        "Quad seat forward",
        "Boat seat height",
        "Boat seat forward",
        "Aircraft seat height",
        "Aircraft seat forward",
        "Reset all seat offsets",
    ],
    &[
        "Driver's visor",
        "Passenger's visor",
        "Flip angle",
        "Key for your visor",
        "On the pad",
        "Left mirror",
        "Right mirror",
        "Rearview mirror",
        "Reset mirrors and visors",
    ],
];

fn on(tab: Tab) -> MenuState {
    MenuState { tab, ..MenuState::new() }
}

/// In a car whose mirrors move, its passenger's visor down.
fn driving() -> Live {
    let adjust = MirrorAdjust { left_yaw_deg: 12.0, left_pitch_deg: -3.0, ..MirrorAdjust::default() };
    let mut bones = [BoneStatus::Active; 5];
    bones[1] = BoneStatus::Static;
    Live {
        seat: Some((VehicleClass::Car, 0x1A2B_3C4D)),
        eyes: Some((-0.03, 0.075)),
        repaired: false,
        manual: true,
        mirrors: Some(LiveStatus {
            model_hash: 0x1A2B_3C4D,
            seat_role: SeatRole::Driver,
            bones,
            visor_l_down: false,
            visor_r_down: true,
            adjust,
            has_saved: true,
        }),
    }
}

fn shown(st: &MenuState, live: &Live) -> View {
    view(st, &Config::default(), &DriveCamConfig::default(), live, Device::Keyboard)
}

#[test]
fn every_tab_has_all_its_rows() {
    for live in [Live::default(), driving()] {
        for tab in TABS {
            let mut st = on(tab);
            let v = shown(&st, &live);
            assert_eq!(v.rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ROWS[tab as usize]);
            assert_eq!((v.rows.len(), v.tab, v.palette.is_some()), (st.row_count(), tab as usize, tab == Tab::Colors));
            for i in 0..v.rows.len() {
                st.selected = i;
                let hints = shown(&st, &live).hints;
                assert!(hints.first().is_some_and(|h| h.text == "Move") && hints.last().is_some_and(|h| h.text == "Close"));
            }
        }
    }
    // A zone's shades stand under it, whichever it is, and the rows are what `color_row_kind` says.
    for (i, zone) in COLOR_ZONES.into_iter().enumerate() {
        let st = MenuState { rgb_open: Some(zone), selected: i, ..on(Tab::Colors) };
        let v = shown(&st, &Live::default());
        assert_eq!(v.rows.len(), st.row_count());
        for (row, of) in v.rows.iter().enumerate() {
            let label = match color_row_kind(&st, row) {
                ColorRow::Zone(z) => z.label(),
                ColorRow::Rgb(z, part) if z == zone => ["Red", "Green", "Blue"][part as usize],
                ColorRow::Rgb(..) => "another zone's",
                ColorRow::ResetAll => "Reset all colors",
            };
            assert_eq!((of.label.as_str(), of.under), (label, (i + 1..i + 4).contains(&row)));
        }
        assert_eq!(v.palette.unwrap().title, zone.label());
    }
}

#[test]
fn what_a_file_says_is_what_the_rows_show() {
    let ini = "speedometer = kmh\nspeedometer_layout = man6\nspeedometer_scale = 1.5\nmenu_key = [\nmenu_button = off\n\
               repair_key = PGUP\nmanual_hands_off = VIEW\nrepair_button = LS\n";
    let cfg = Config::parse(ini);
    let v = |tab| view(&on(tab), &cfg, &DriveCamConfig::default(), &Live::default(), Device::Keyboard).rows;
    let hud = v(Tab::Hud);
    assert_eq!(hud[0].control, Control::Choice { text: "Man6 Box".into(), at: 3, count: 6 });
    assert_eq!(hud[1].control, Control::Choice { text: "km/h".into(), at: 1, count: 3 });
    assert_eq!(hud[2].control, Control::Slider { text: "1.50x".into(), share: 0.5 });
    assert_eq!(hud[9].control, Control::Choice { text: "Off".into(), at: 0, count: 0 });
    let Control::Keys { caps, waiting: false } = &v(Tab::Seats)[1].control else { panic!() };
    assert_eq!(caps, &[Cap::Key("Page Up".into())]);
    let Control::Keys { caps, .. } = &v(Tab::Seats)[2].control else { panic!() };
    assert_eq!(caps, &[Cap::Pad(larp_ui::menu::PadKey::View), Cap::Pad(larp_ui::menu::PadKey::Ls)]);
    // Every key that can be bound has a name a player knows, and every combination its glyphs.
    for vk in (0..=255).filter(|&vk| is_bindable_vk(vk)) {
        let rows =
            view(&on(Tab::Hud), &Config { menu_key: vk, ..cfg }, &DriveCamConfig::default(), &Live::default(), Device::Xbox)
                .rows;
        let Control::Keys { caps, .. } = &rows[8].control else { panic!("{vk:#x}") };
        assert!(matches!(&caps[..], [Cap::Key(name)] if !name.is_empty() && !name.starts_with("0x")), "{caps:?}");
    }
    for button in &PAD_COMBO_CHOICES[1..] {
        let cfg = Config { menu_button: *button, ..Config::default() };
        let rows = view(&on(Tab::Hud), &cfg, &DriveCamConfig::default(), &Live::default(), Device::Xbox).rows;
        assert!(matches!(&rows[9].control, Control::Keys { caps, .. } if caps.len() == 2), "{:?}", rows[9].control);
    }
}

fn now(st: &MenuState) -> Vec<Row> {
    let live = Live { manual: manual_gearbox::is_manual(), ..Live::default() };
    view(st, &config::snapshot(), &drivecam::config_snapshot(), &live, Device::Keyboard).rows
}

/// Run by `every_hook_finds_its_place_in_the_title`, which has it installed: every row's control does, by the keys
/// and by the mouse, what is drawn. The settings are as before at the end.
pub(crate) fn every_control_does_what_it_shows() {
    let (was, at) = (config::snapshot(), Instant::now());
    for tab in TABS {
        let mut st = MenuState { rgb_open: (tab == Tab::Colors).then_some(ColorZone::Needle), ..on(tab) };
        for i in 0..st.row_count() {
            st.selected = i;
            let row = now(&st).swap_remove(i);
            let name = format!("{} {}", tab.label(), row.label);
            assert_eq!(set_slider_frac(&mut st, i, 0.5, at), matches!(row.control, Control::Slider { .. }), "{name}");
            if row.off {
                adjust_selected(&mut st, 1, true, at);
                assert_eq!(now(&st)[i], row, "{name}: nothing to do it with");
                continue;
            }
            match row.control {
                Control::Slider { .. } => {
                    let share = |st: &MenuState| match &now(st)[i].control {
                        Control::Slider { share, .. } => *share,
                        other => panic!("{name}: {other:?}"),
                    };
                    for to in [0.0, 0.2, 0.8, 1.0, 0.5] {
                        set_slider_frac(&mut st, i, to, at);
                        assert!((share(&st) - to).abs() < 0.03, "{name}: {to} shows as {}", share(&st));
                    }
                    let before = share(&st);
                    adjust_selected(&mut st, 1, false, at);
                    assert!(share(&st) > before, "{name}: a step up");
                    adjust_selected(&mut st, -1, false, at);
                    assert!((share(&st) - before).abs() < 0.001, "{name}: and back");
                }
                Control::Switch(on) => {
                    for on in [!on, on] {
                        adjust_selected(&mut st, 0, true, at);
                        assert_eq!(now(&st)[i].control, Control::Switch(on), "{name}");
                    }
                }
                Control::Choice { ref text, at: from, count } if count > 0 => {
                    let mut seen = std::collections::HashSet::new();
                    for step in 1..=count {
                        adjust_selected(&mut st, 1, false, at);
                        let Control::Choice { text, at, .. } = now(&st).swap_remove(i).control else { panic!("{name}") };
                        assert_eq!(at, (from + step) % count, "{name}");
                        seen.insert(text);
                    }
                    assert!(seen.len() == count && seen.contains(text), "{name}: {seen:?}");
                }
                Control::Choice { ref text, .. } => {
                    adjust_selected(&mut st, 1, false, at);
                    assert_ne!(&now(&st)[i].control, &Control::Choice { text: text.clone(), at: 0, count: 0 }, "{name}");
                    adjust_selected(&mut st, -1, false, at);
                    assert_eq!(now(&st)[i], row, "{name}: and back");
                }
                Control::Keys { .. } => {
                    adjust_selected(&mut st, 0, true, at);
                    assert!(st.binding.take().is_some(), "{name}: waits for one");
                }
                Control::Button(_) | Control::Text(..) => {
                    adjust_selected(&mut st, 0, true, at);
                    assert_eq!(st.binding, None);
                }
                Control::Primary | Control::None => panic!("{name}"),
            }
        }
        assert_eq!(st.binding, None);
    }
    let c = config::snapshot();
    assert_eq!(
        (c.dial_colors, c.speedometer_scale),
        (DialColors::default(), Config::default().speedometer_scale),
        "both were reset"
    );

    // The mouse: a slider follows it past its end, the arrows, a colour of the palette.
    let size = [1920, 1080];
    let live = || Live { manual: manual_gearbox::is_manual(), ..Live::default() };
    let (mut screen, mut st, mut t) = (Screen::default(), on(Tab::Hud), Instant::now());
    let mut step = |screen: &mut Screen, st: &mut MenuState, to: [f32; 2], down: bool| {
        t += Duration::from_millis(100);
        screen.mouse(st, Mouse { at: Some(to), down, wheel: 0.0 }, t);
        let v = view(st, &config::snapshot(), &drivecam::config_snapshot(), &live(), Device::Keyboard);
        for _ in 0..80 {
            screen.menu(v.clone(), size, t);
            t += Duration::from_millis(16);
        }
    };
    let hit =
        |screen: &Screen, what: &dyn Fn(Hot) -> bool| screen.hits.iter().find(|h| what(h.what)).expect("it is drawn").rect;
    step(&mut screen, &mut st, [1.0, 1.0], false);
    let track = hit(&screen, &|h| matches!(h, Hot::Menu(On::Track { row: 3, .. })));
    step(&mut screen, &mut st, track.center(), true);
    assert!((config::snapshot().speedometer_opacity - 0.55).abs() < 0.03 && st.selected == 3 && st.dirty);
    step(&mut screen, &mut st, [track.x1 + 300.0, 900.0], true);
    assert_eq!((config::snapshot().speedometer_opacity, st.selected), (1.0, 3));
    step(&mut screen, &mut st, [track.x1 + 300.0, 900.0], false);
    let beside = hit(&screen, &|h| h == Hot::Menu(On::Row(3)));
    step(&mut screen, &mut st, [beside.x0 + 5.0, beside.center()[1]], true);
    assert_eq!(config::snapshot().speedometer_opacity, 1.0, "a click on its name changes nothing");
    step(&mut screen, &mut st, [1.0, 1.0], false);
    for (what, layout) in
        [(On::More(0), SpeedoLayout::Forza), (On::Less(0), SpeedoLayout::Dial), (On::Row(0), SpeedoLayout::Forza)]
    {
        config::update_live(
            |c| {
                if what == On::More(0) {
                    c.speedometer_layout = SpeedoLayout::Dial
                }
            },
            false,
        );
        let r = hit(&screen, &|h| h == Hot::Menu(what));
        step(&mut screen, &mut st, [r.x0 + 4.0, r.center()[1]], true);
        step(&mut screen, &mut st, [1.0, 1.0], false);
        assert_eq!(config::snapshot().speedometer_layout, layout, "{what:?}");
    }
    st.turn_to(Tab::Colors);
    step(&mut screen, &mut st, [1.0, 1.0], false);
    let row = hit(&screen, &|h| h == Hot::Menu(On::Row(2)));
    step(&mut screen, &mut st, [row.x0 + 5.0, row.center()[1]], false);
    assert_eq!(st.selected, 2, "picked as the pointer goes over it");
    step(&mut screen, &mut st, [row.x0 + 5.0, row.center()[1]], true);
    assert_eq!((st.rgb_open, st.selected), (Some(ColorZone::Redline), 2), "its shades");
    // The palette is Redline's until another is picked: with its shades open, and closed again; not the zone's whose row the
    // pointer crosses on its way down.
    for (color, open) in [(19, true), (5, false)] {
        let on_way = screen.hits.iter().filter(|h| matches!(h.what, Hot::Menu(On::Row(_)))).next_back().unwrap().rect.center();
        step(&mut screen, &mut st, on_way, false);
        assert!(st.selected > 5 && palette_zone(&st) == ColorZone::Redline);
        let to = hit(&screen, &|h| h == Hot::Color(color)).center();
        step(&mut screen, &mut st, to, true);
        assert_eq!((config::snapshot().dial_colors.redline, st.rgb_open.is_some()), (COLOR_PRESETS[color].rgb, open));
        step(&mut screen, &mut st, to, false);
        if open {
            step(&mut screen, &mut st, [row.x0 + 5.0, row.center()[1]], true);
            step(&mut screen, &mut st, [1.0, 1.0], false);
        }
    }
    step_nav(&mut st, false, true, false, false, false, false, false, false, Instant::now());
    assert_eq!((st.selected, palette_zone(&st)), (0, ColorZone::Low), "a key picks for the palette too");
    config::update_live(|c| *c = was, false);
}

/// The menu drawn until nothing moves in it.
fn settle(screen: &mut Screen, v: &View, size: [u32; 2], t: &mut Instant) -> usize {
    for made in 0..400 {
        *t += Duration::from_millis(16);
        if screen.menu(v.clone(), size, *t).is_none() {
            return made;
        }
    }
    panic!("it never comes to rest")
}

#[test]
fn nothing_is_drawn_while_nothing_changes() {
    let size = [1920, 1080];
    let (mut screen, mut st, mut t) = (Screen::default(), on(Tab::Hud), Instant::now());
    let v = |st: &MenuState| shown(st, &Live::default());
    assert!(settle(&mut screen, &v(&st), size, &mut t) > 5, "it comes in over some pictures");
    let mut quiet = |screen: &mut Screen, v: &View| {
        t += Duration::from_millis(16);
        screen.menu(v.clone(), size, t).is_none()
    };
    assert!((0..100).all(|_| quiet(&mut screen, &v(&st))));
    let at = |screen: &Screen, what: On| screen.hits.iter().find(|h| h.what == Hot::Menu(what)).unwrap().rect.center();
    let mouse = |screen: &mut Screen, st: &mut MenuState, to: [f32; 2]| {
        screen.mouse(st, Mouse { at: Some(to), ..Mouse::default() }, Instant::now())
    };

    // The pointer beside the menu, then within one row, changes nothing; onto a row, onto its arrow, and off it do.
    let [x, y] = at(&screen, On::Row(1));
    mouse(&mut screen, &mut st, [1500.0, 500.0]);
    mouse(&mut screen, &mut st, [1510.0, 520.0]);
    assert!(quiet(&mut screen, &v(&st)));
    mouse(&mut screen, &mut st, [x - 200.0, y]);
    assert_eq!(st.selected, 1);
    assert!(!quiet(&mut screen, &v(&st)));
    while !quiet(&mut screen, &v(&st)) {}
    mouse(&mut screen, &mut st, [x - 190.0, y + 3.0]);
    assert!(quiet(&mut screen, &v(&st)));
    let less = at(&screen, On::Less(1));
    mouse(&mut screen, &mut st, less);
    assert!(!quiet(&mut screen, &v(&st)), "the arrow lights up");
    while !quiet(&mut screen, &v(&st)) {}
    // A key moves the cursor: the pointer lets go of it, and does not take it back by resting there.
    step_nav(&mut st, false, true, false, false, false, false, false, false, Instant::now());
    mouse(&mut screen, &mut st, less);
    assert_eq!(st.selected, 2);
    assert!(!quiet(&mut screen, &v(&st)));
    while !quiet(&mut screen, &v(&st)) {}
    mouse(&mut screen, &mut st, less);
    assert!(st.selected == 2 && quiet(&mut screen, &v(&st)));
    // A value of the game's, or another size, is a new drawing.
    let mut other = v(&st);
    other.rows[0].control = Control::Choice { text: "Forza".into(), at: 1, count: 6 };
    assert!(!quiet(&mut screen, &other));
    while !quiet(&mut screen, &other) {}
    assert!(screen.menu(other, [2560, 1080], Instant::now()).is_some());
}

#[test]
fn the_mouse_reaches_every_row_and_leaves_a_wait_alone() {
    for size in [[1280, 720], [1920, 1080], [3440, 1440]] {
        for tab in TABS {
            let (mut screen, mut st, mut t) = (Screen::default(), on(tab), Instant::now());
            let v = shown(&st, &driving());
            let mut seen = vec![false; v.rows.len()];
            let mut wheel = 0.0;
            for _ in 0..v.rows.len() + 1 {
                settle(&mut screen, &v, size, &mut t);
                for h in &screen.hits {
                    if let Hot::Menu(On::Row(i)) = h.what {
                        seen[i] |= h.rect.h() > 20.0;
                    }
                }
                let over = screen.hits.iter().find(|h| matches!(h.what, Hot::Menu(On::Row(_)))).unwrap().rect.center();
                screen.mouse(&mut st, Mouse { at: Some(over), down: false, wheel }, t);
                wheel = 1.0;
            }
            assert!(seen.iter().all(|&s| s), "{size:?} {}: {seen:?}", tab.label());
        }
    }
    // While a key is waited for, a click on a row or a tab does nothing, and the cross closes.
    let (mut screen, mut st, mut t) = (Screen::default(), on(Tab::Hud), Instant::now());
    (st.selected, st.binding) = (8, Some(BindTarget::MenuKey));
    let v = shown(&st, &Live::default());
    assert!(matches!(v.rows[8].control, Control::Keys { waiting: true, .. }) && v.hints[0].text == "No key");
    for _ in 0..80 {
        t += Duration::from_millis(16);
        screen.menu(v.clone(), [1920, 1080], t);
    }
    let rect = |screen: &Screen, what: Hot| screen.hits.iter().find(|h| h.what == what).unwrap().rect;
    let click = |st: &mut MenuState, screen: &mut Screen, r: Rect| {
        screen.mouse(st, Mouse { at: Some([1.0, 1.0]), ..Mouse::default() }, t);
        screen.mouse(st, Mouse { at: Some(r.center()), down: true, wheel: 0.0 }, t)
    };
    for what in [Hot::Menu(On::Row(1)), Hot::Menu(On::Tab(3))] {
        let r = rect(&screen, what);
        click(&mut st, &mut screen, r);
        assert_eq!((st.tab, st.selected, st.binding), (Tab::Hud, 8, Some(BindTarget::MenuKey)));
    }
    let r = rect(&screen, Hot::Close);
    assert_eq!(click(&mut st, &mut screen, r), screen::Asked::Close);
    assert_eq!(st.binding, None);
    // And without one, a tab is turned to and a key's row waits, at once: no key is held from the click.
    let r = rect(&screen, Hot::Menu(On::Row(8)));
    click(&mut st, &mut screen, r);
    assert_eq!((st.binding.take(), st.bind_wait_release), (Some(BindTarget::MenuKey), false));
    let r = rect(&screen, Hot::Menu(On::Tab(3)));
    click(&mut st, &mut screen, r);
    assert_eq!((st.tab, st.selected), (Tab::CamFov, 0));
}

/// `LARP_UI_PICTURES=<folder>` keeps the pictures.
#[test]
fn the_menu_and_its_pictures() {
    // (Once more if the letters' page ran full on the way: other tests write on it too.)
    let whole = |make: &dyn Fn() -> Draw| (0..4).map(|_| make()).find(|d| !d.short()).expect("room for the letters");
    let made = |v: &View, size: [u32; 2]| {
        whole(&|| {
            let mut scene = Scene::default();
            scene.side(v, size, 0.016, None);
            let drawn: Drawn = scene.side(v, size, 10.0, None);
            assert!(drawn.hits.iter().all(|h| h.rect.cut(drawn.panel) == h.rect));
            drawn.scene
        })
    };
    let picture = |name: &str, st: &MenuState, live: &Live, size: [u32; 2], device: Device| {
        let mut cfg = Config { menu_key: config::key::F9, repair_key: b'K', ..Config::default() };
        cfg.dial_colors.redline = COLOR_PRESETS[10].rgb;
        cfg.manual_over_rev_limit = 0.0;
        cfg.dial_colors.needle = Some([0x12, 0xC8, 0xF0]);
        larp_ui::soft::keep(name, &made(&view(st, &cfg, &DriveCamConfig::default(), live, device), size));
    };
    let hd = [1920, 1080];
    let (away, car, keys) = (Live::default(), driving(), Device::Keyboard);
    picture("fpv-hud", &on(Tab::Hud), &away, hd, keys);
    picture(
        "fpv-hud-waits",
        &MenuState { selected: 8, binding: Some(BindTarget::MenuKey), ..on(Tab::Hud) },
        &away,
        hd,
        keys,
    );
    picture("fpv-colors", &MenuState { selected: 2, palette: ColorZone::Redline, ..on(Tab::Colors) }, &away, hd, keys);
    picture(
        "fpv-colors-shades",
        &MenuState { selected: 4, rgb_open: Some(ColorZone::Needle), ..on(Tab::Colors) },
        &away,
        hd,
        keys,
    );
    picture("fpv-shifting", &MenuState { selected: 9, ..on(Tab::Shifting) }, &car, hd, keys);
    picture("fpv-camera", &MenuState { selected: 6, ..on(Tab::CamFov) }, &away, hd, keys);
    picture("fpv-vehicle", &MenuState { selected: 5, ..on(Tab::Seats) }, &car, hd, keys);
    picture("fpv-vehicle-on-foot", &on(Tab::Seats), &away, hd, Device::Xbox);
    picture("fpv-mirrors", &MenuState { selected: 5, ..on(Tab::Mirrors) }, &car, hd, Device::PlayStation);
    picture("fpv-mirrors-on-foot", &on(Tab::Mirrors), &away, hd, keys);
    picture("fpv-hud-720", &on(Tab::Hud), &away, [1280, 720], keys);
    picture(
        "fpv-colors-720",
        &MenuState { selected: 4, rgb_open: Some(ColorZone::Needle), ..on(Tab::Colors) },
        &away,
        [1280, 720],
        Device::Xbox,
    );
    picture("fpv-vehicle-2560", &on(Tab::Seats), &car, [2560, 1080], keys);
    picture("fpv-camera-3440", &on(Tab::CamFov), &away, [3440, 1440], keys);
    picture("fpv-colors-3840", &MenuState { selected: 2, palette: ColorZone::Redline, ..on(Tab::Colors) }, &away, [3840, 2160], keys);
    let adjust = MirrorAdjust { left_yaw_deg: 12.5, left_pitch_deg: -8.0, ..MirrorAdjust::default() };
    for (name, target, device) in [("fpv-aim", AimMirror::Left, keys), ("fpv-aim-pad", AimMirror::Rear, Device::Xbox)] {
        larp_ui::soft::keep(name, &whole(&|| larp_ui::menu::side::aim(&aim(target, adjust, device), hd)));
    }

    // What a drawing costs: the first one has every letter to make.
    let (v, mut scene) = (shown(&on(Tab::Seats), &driving()), Scene::default());
    let mut took = (0..200).map(|_| {
        let at = Instant::now();
        scene.side(&v, [3840, 2160], 0.016, None);
        at.elapsed()
    });
    let (first, mut later) = (took.next().unwrap(), took.collect::<Vec<_>>());
    later.sort();
    println!(
        "a drawing at 3840x2160: the first {first:?}, later ones {:?} (the longest {:?})",
        later[later.len() / 2],
        later.last()
    );
}

#[test]
fn color_preset_cycling_wraps_cleanly() {
    assert_eq!(cycle_preset(None, 1), COLOR_PRESETS[1].rgb);
    assert_eq!(cycle_preset(None, -1), COLOR_PRESETS[COLOR_PRESETS.len() - 1].rgb);
    assert_eq!(cycle_preset(COLOR_PRESETS[1].rgb, -1), None);
}

#[test]
fn fov_adjust_steps_and_wraps_to_default() {
    assert_eq!(adjust_fov(0.0, 1), 80.0);
    assert_eq!(adjust_fov(90.0, 1), 91.0);
    assert_eq!(adjust_fov(60.0, -1), 0.0);
    assert_eq!(adjust_fov(130.0, 1), 0.0);
}

#[test]
fn bindable_vk_rejects_mouse_buttons_and_modifiers() {
    for vk in [0x00, 0x01, 0x02, 0x04, 0x05, 0x06, 0x08, 0x0D, 0x10, 0x11, 0x12, 0x1B, 0x20, 0x2E] {
        assert!(!is_bindable_vk(vk), "vk {vk:#x} must not be bindable");
    }
    for vk in [
        0x75,
        0x77,
        b'R',
        b'0',
        0x60,
        0x6A,
        0x6B,
        0x6D,
        0x6E,
        0x6F,
        config::key::INSERT,
        config::key::HOME,
        config::key::BACKTICK,
    ] {
        assert!(is_bindable_vk(vk), "vk {vk:#x} should be bindable");
    }
}
