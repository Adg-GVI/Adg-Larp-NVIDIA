//! A menu of each kind, drawn at every size for every pad: nothing overlaps, everything can be reached, and (with
//! `LARP_UI_PICTURES`) a picture of each for a person to look at.

use super::*;

const SIZES: [[u32; 2]; 10] =
    [[1280, 720], [1366, 768], [1920, 1080], [1920, 1200], [2560, 1440], [3440, 1440], [3840, 2160], [4296, 1800], [5120, 1440], [1024, 768]];
const DEVICES: [Device; 3] = [Device::Keyboard, Device::Xbox, Device::PlayStation];

fn key(name: &str) -> Cap {
    Cap::Key(name.to_owned())
}

/// The cap of a pad's button, or the key that does the same.
fn cap(device: Device, pad: PadKey, name: &str) -> Cap {
    if device == Device::Keyboard { key(name) } else { Cap::Pad(pad) }
}

fn action(cap: Cap, label: &str, count: usize, primary: bool, on: bool) -> Action {
    Action { cap, label: label.into(), count, primary, on }
}

fn hint(caps: &[Cap], text: &str) -> Hint {
    Hint { caps: caps.to_vec(), text: text.into() }
}

fn fact(label: &str, value: &str, t: Tone) -> (String, String, Tone) {
    (label.into(), value.into(), t)
}

/// The tabs, the foot and the hints as they are on a page of settings.
fn base(tab: usize, device: Device, waiting: usize) -> View {
    let tabs = [("Game", Icon::Play), ("Picture", Icon::Screen), ("Quality", Icon::Star), ("Addons", Icon::Puzzle), ("Controls", Icon::Gamepad)];
    let tabs = tabs.into_iter().enumerate().map(|(i, (name, icon))| Tab { name: name.into(), icon, changed: i == 1 && waiting > 0 });
    let updown = if device == Device::Keyboard { vec![key("↑"), key("↓")] } else { vec![Cap::Pad(PadKey::UpDown)] };
    View {
        tabs: tabs.collect(),
        tab,
        device,
        actions: vec![
            action(cap(device, PadKey::X, "F"), "Apply", waiting, waiting > 0, waiting > 0),
            action(cap(device, PadKey::Y, "R"), "Apply and restart", 0, false, waiting > 0),
            action(cap(device, PadKey::View, "Z"), "Undo", 0, false, waiting > 0),
        ],
        hints: vec![
            hint(&updown, "Move"),
            hint(&[cap(device, PadKey::A, "Enter")], "Select"),
            hint(&[cap(device, PadKey::B, "Esc")], "Close"),
        ],
        ..View::default()
    }
}

fn start(device: Device) -> View {
    let row = |section: Option<&str>, icon, label: &str, sub: &str, control| Row {
        section: section.map(Into::into),
        icon: Some(icon),
        label: label.into(),
        sub: sub.into(),
        control,
        ..Row::default()
    };
    View {
        title: "Welcome to Leonida".into(),
        subtitle: "Everything is loaded. The pipelines are built, the add-ons are in.".into(),
        rows: vec![
            row(None, Icon::Play, "Enter game", "Straight on to the title's own start", Control::Primary),
            row(Some("This run"), Icon::Puzzle, "Add-ons", "Z-ROX, Spotify and First person are on", Control::Button("Open".into())),
            row(None, Icon::Clock, "Pipelines", "", Control::Text("16,384 of 16,384 ready".into(), Tone::Good)),
            row(None, Icon::Info, "Build", "", Control::Text("2026-12-27 · 7f3a9c1".into(), Tone::Plain)),
            row(Some("Leave"), Icon::Restart, "Restart the game", "With the settings as they are in the file", Control::Button("Restart".into())),
            row(None, Icon::Power, "Exit to Windows", "What was not saved in the game is lost", Control::Button("Exit".into())),
        ],
        about: About {
            title: "Enter game".into(),
            text: "Closes this menu and hands the pad and the keys to the game. Press F10 at any time to come back.".into(),
            facts: vec![fact("Console", "Series X", Tone::Plain), fact("Output", "3440 × 1440", Tone::Plain), fact("Upscaler", "DLSS Quality", Tone::Accent)],
            warning: None,
        },
        at_start: true,
        ..base(0, device, 0)
    }
}

fn picture(device: Device) -> View {
    let choice = |text: &str, at, count| Control::Choice { text: text.into(), at, count };
    let share = |share: f32| Control::Slider { text: format!("{share:.1}"), share };
    let row = |label: &str, control| Row { label: label.into(), control, ..Row::default() };
    let mut rows = vec![
        Row { section: Some("Display".into()), badge: Some(("restart".into(), Tone::Wait)), changed: true, ..row("Display resolution", choice("3440 × 1440", 11, 15)) },
        row("Window mode", choice("Borderless", 0, 2)),
        Row { badge: Some(("restart".into(), Tone::Wait)), ..row("HDR", Control::Switch(false)) },
        Row { badge: Some(("fixed".into(), Tone::Bad)), off: true, ..row("Console profile", choice("Series X", 0, 2)) },
        row("Frame-rate cap", choice("Title's own", 0, 4)),
        Row { section: Some("Upscaling".into()), ..row("Upscaler", choice("DLSS Ray Reconstruction", 2, 4)) },
        Row { changed: true, ..row("Render resolution (upscaler)", choice("Ultra performance", 6, 7)) },
        row("Reflections (DLSS RR)", choice("Raw", 1, 2)),
        Row { changed: true, ..row("Upscaler sharpening", share(0.3)) },
        Row { section: Some("Frame generation".into()), ..row("Frame generation", choice("2x", 1, 4)) },
        row("Frame generator", choice("DLSS", 0, 3)),
        row("NVIDIA Reflex", choice("On", 1, 3)),
        Row { section: Some("Neural rendering".into()), ..row("DLSS 5 (neural rendering)", Control::Switch(true)) },
        row("DLSS 5 intensity", share(1.0)),
        row("DLSS 5 structure", share(0.7)),
        row("DLSS 5 tone", share(0.3)),
        row("DLSS 5 model", choice("A", 0, 3)),
        row("DLSS 5 on characters", share(0.5)),
        Row { section: Some("Ray tracing".into()), badge: Some(("restart".into(), Tone::Wait)), ..row("Ray tracing", Control::Switch(true)) },
        row("Global illumination quality", choice("High", 2, 4)),
        row("Reflections quality", choice("Ultra", 3, 4)),
        Row { off: true, badge: Some(("not on this card".into(), Tone::Dim)), ..row("Shadows of local lights", choice("Medium", 1, 4)) },
    ];
    for (i, name) in ["Object distance", "Texture detail", "Temporal anti-aliasing", "Motion blur", "Motion blur limit", "Depth of field", "Film grain", "Vignette"].iter().enumerate() {
        let section = (i == 0).then(|| "Detail".to_owned());
        rows.push(Row { section, ..row(name, if i % 3 == 0 { choice("Title's own", 0, 6) } else { Control::Switch(i % 2 == 0) }) });
    }
    View {
        title: "Picture".into(),
        subtitle: "What the game is drawn at, what makes it larger and smoother, and how much detail it has.".into(),
        rows,
        cursor: 6,
        about: About {
            title: "Render resolution (upscaler)".into(),
            text: "The size the game is drawn at while DLSS or FSR upscales, each side as a part of the output's. Lower is faster and softer; native gives the best edges and costs the most.".into(),
            facts: vec![
                fact("Drawn at", "1147 × 480", Tone::Plain),
                fact("Takes effect", "At once", Tone::Good),
                fact("Default", "Quality with 20 GB of card memory or more, else performance", Tone::Plain),
            ],
            warning: Some("Ultra performance is made for 8K: at 1440 rows fine things shimmer.".into()),
        },
        ..base(1, device, 3)
    }
}

fn addons(device: Device) -> View {
    let row = |icon, label: &str, sub: &str, sub_tone, on| Row {
        icon: Some(icon),
        label: label.into(),
        sub: sub.into(),
        sub_tone,
        control: Control::Switch(on),
        ..Row::default()
    };
    let opener = |name: &str, with: PadKey| if device == Device::Keyboard { vec![key(name)] } else { vec![Cap::Pad(PadKey::Rb), Cap::Pad(with)] };
    View {
        title: "Addons".into(),
        subtitle: "What adds to the game. Each is on or off by itself.".into(),
        rows: vec![
            Row { button: Some("Open menu".into()), keys: opener("F4", PadKey::Left), badge: Some(("restart".into(), Tone::Wait)), changed: true, ..row(Icon::Wrench, "Z-ROX mod menu", "In the game · Trainer: player, vehicles, weapons, money", Tone::Good, true) },
            Row { button: Some("Settings".into()), ..row(Icon::Music, "Spotify", "Signed in, on the car radio", Tone::Good, true) },
            Row { button: Some("Open menu".into()), keys: opener("F9", PadKey::Down), ..row(Icon::Eye, "First person and driving", "In the game · First person, a driving camera, mirrors", Tone::Good, true) },
            Row { button: Some("Settings".into()), ..row(Icon::Gauge, "Benchmark", "Not started: the flight's path is missing", Tone::Bad, true) },
            Row { section: Some("What you own".into()), ..row(Icon::Star, "Ultimate Edition", "The game has it · Its vehicles, weapons and outfits", Tone::Good, true) },
            row(Icon::Palm, "Vintage Vice City Pack", "The pre-order bonus", Tone::Dim, false),
            row(Icon::Plus, "GTA+", "The membership's benefits in the story", Tone::Dim, false),
        ],
        cursor: 1,
        about: About {
            title: "Spotify".into(),
            text: "Your own Spotify as a station of the car radio and as an app on the phone. The music comes from your account; the game's own stations stay as they are.".into(),
            facts: vec![fact("State", "Playing", Tone::Good), fact("Takes effect", "At once", Tone::Plain), fact("Page", "Enter opens its settings", Tone::Plain)],
            warning: None,
        },
        note: Some(("Spotify is on: signed in as before.".into(), Tone::Good)),
        ..base(3, device, 1)
    }
}

fn addon(device: Device) -> View {
    let row = |label: &str, control| Row { label: label.into(), control, ..Row::default() };
    View {
        title: "Spotify".into(),
        subtitle: "The car radio's own station and the phone's app.".into(),
        crumb: Some("Addons".into()),
        rows: vec![
            Row { section: Some("Account".into()), sub: "Opens your browser; the menu waits for it".into(), ..row("Sign in", Control::Button("Sign out".into())) },
            row("Playing on", Control::Text("This PC".into(), Tone::Good)),
            Row { section: Some("Sound".into()), ..row("Volume", Control::Slider { text: "80 %".into(), share: 0.8 }) },
            row("Quality", Control::Choice { text: "Very high".into(), at: 3, count: 4 }),
            row("Quieter while people talk", Control::Switch(true)),
            Row { section: Some("In the game".into()), ..row("Station's place on the wheel", Control::Choice { text: "After Vice City FM".into(), at: 4, count: 21 }) },
            row("Show the song's name", Control::Switch(false)),
            row("Last error", Control::Text("None in this run, and none in the one before".into(), Tone::Dim)),
        ],
        cursor: 2,
        about: About {
            title: "Volume".into(),
            text: "How loud the station is beside the game's own. It follows the game's radio volume too.".into(),
            facts: vec![fact("Takes effect", "At once", Tone::Good)],
            warning: None,
        },
        ..base(3, device, 0)
    }
}

fn controls(device: Device) -> View {
    let row = |label: &str, caps: Vec<Cap>, waiting| Row { label: label.into(), control: Control::Keys { caps, waiting }, ..Row::default() };
    View {
        title: "Controls".into(),
        subtitle: "Keys and mouse. A change counts at once.".into(),
        rows: vec![
            Row { section: Some("On foot".into()), ..row("Move forward", vec![key("W")], false) },
            row("Sprint", vec![key("Shift")], false),
            row("Jump, climb", vec![key("Space")], true),
            row("Take cover", vec![key("Q"), key("Mouse 4")], false),
            row("Aim", vec![key("Right button")], false),
            row("Phone", vec![key("↑")], false),
            row("Lie down", vec![], false),
            Row { section: Some("Driving".into()), ..row("Handbrake", vec![key("Space")], false) },
            row("Horn", vec![key("E")], false),
            row("Next station", vec![Cap::Pad(PadKey::LeftRight), Cap::Pad(PadKey::View), Cap::Pad(PadKey::Lt)], false),
            Row { section: Some("Mouse".into()), label: "Sensitivity".into(), control: Control::Slider { text: "1.4".into(), share: 0.35 }, ..Row::default() },
        ],
        cursor: 2,
        about: About {
            title: "Jump, climb".into(),
            text: "Press the new key or mouse button. Esc or the pad's B keeps the old one.".into(),
            facts: vec![fact("Now", "Space", Tone::Plain), fact("Default", "Space", Tone::Plain)],
            warning: Some("Space is the handbrake in a car: that stays.".into()),
        },
        ..base(4, device, 0)
    }
}

fn question(device: Device) -> View {
    View {
        dialog: Some(Dialog {
            title: "Three changes are not applied".into(),
            text: "Display resolution, Render resolution and Upscaler sharpening wait. Closing the menu now drops them; the game goes on with what it has.".into(),
            buttons: vec!["Drop them".into(), "Apply".into(), "Back to the menu".into()],
            at: 1,
            danger: true,
        }),
        ..picture(device)
    }
}

fn opened(device: Device) -> View {
    let sizes = "The screen's shape|The screen's own|The title's 16:9|1920 × 1080|2560 × 1440|3200 × 1800|3840 × 2160|1920 × 1200|2560 × 1600|2560 × 1080|3440 × 1440|3840 × 1600|4296 × 1800|3840 × 1080|5120 × 1440";
    let names = sizes.split('|').map(Into::into).collect();
    View { cursor: 0, values: Some(Values { names, at: 11, set: 10 }), ..picture(device) }
}

/// The rows fade out at an end where more follow, and only there.
#[test]
fn the_lists_ends_are_soft_where_more_follows() {
    let size = [1920, 1080];
    let (mut view, mut scene) = (View { cursor: 0, ..picture(Device::Xbox) }, Scene::default());
    // Whether there are strips, a few pixels high each, at the list's top and at its foot.
    let mut faint = |view: &View| {
        let drawn = settled(&mut scene, view, size);
        let list = scene.motion.list;
        let thin = drawn.scene.prims.iter().filter(|p| p.clip[3] - p.clip[1] < 8.0 && p.clip[0] < list.x0);
        let strips: Vec<f32> = thin.map(|p| p.clip[1]).collect();
        [strips.iter().any(|&y| y < list.center()[1]), strips.iter().any(|&y| y > list.center()[1])]
    };
    assert_eq!(faint(&view), [false, true]);
    view.cursor = view.rows.len() / 2;
    assert_eq!(faint(&view), [true, true]);
    view.cursor = view.rows.len() - 1;
    assert_eq!(faint(&view), [true, false]);
    assert_eq!(faint(&addons(Device::Xbox)), [false, false]);
}

/// More of everything than there is room for.
fn crowded(device: Device) -> View {
    let long = "A name that goes on and on, as the names of settings do when nobody stops them in time";
    let row = |control| Row {
        icon: Some(Icon::Wrench),
        label: long.into(),
        sub: format!("{long}, and so does what is said of it"),
        control,
        changed: true,
        badge: Some(("not on this card".into(), Tone::Wait)),
        ..Row::default()
    };
    let mut view = base(1, device, 128);
    for name in ["Benchmark", "Recordings", "Diagnostics"] {
        view.tabs.push(Tab { name: name.into(), icon: Icon::Gauge, changed: true });
    }
    let more = [action(cap(device, PadKey::View, "Tab"), "Back to the defaults of this page", 12, false, true), action(key("F12"), long, 0, false, false)];
    view.actions.extend(more);
    view.hints.extend(["Every value", "Search", "Help"].map(|t| hint(&[key("Ctrl"), key("Shift")], t)));
    let keys = ["Left Ctrl", "Mouse 5", "Page Down", "Backspace", "Num Enter"].map(key).to_vec();
    let mut rows = vec![
        Row { section: Some("One".into()), ..row(Control::Choice { text: long.into(), at: 41, count: 120 }) },
        row(Control::Choice { text: long.into(), at: 7, count: 8 }),
        row(Control::Slider { text: "1,000,000 ms".into(), share: 1.0 }),
        row(Control::Keys { caps: keys, waiting: false }),
        row(Control::Text(long.into(), Tone::Bad)),
        row(Control::Button(long.into())),
        Row { section: Some("Two".into()), ..row(Control::Primary) },
        row(Control::None),
    ];
    rows.iter_mut().enumerate().for_each(|(i, r)| r.label = format!("{}: {long}", i + 1));
    View {
        title: long.into(),
        subtitle: format!("{long}. {long}."),
        crumb: Some("Addons".into()),
        rows,
        about: About {
            title: long.into(),
            text: format!("{long}. ").repeat(12),
            facts: vec![fact("Takes effect", long, Tone::Wait), fact(long, long, Tone::Plain), fact("Default", "Off", Tone::Plain)],
            warning: Some(format!("{long}. ").repeat(4)),
        },
        ..view
    }
}

const PAGES: [(&str, fn(Device) -> View); 9] = [
    ("crowded", crowded),
    ("start", start),
    ("picture", picture),
    ("addons", addons),
    ("addon", addon),
    ("controls", controls),
    ("question", question),
    ("values", opened),
    ("empty", |device| base(2, device, 0)),
];

/// The menu standing still.
fn settled(scene: &mut Scene, view: &View, size: [u32; 2]) -> Drawn {
    scene.draw(view, size, 0.016, None);
    scene.draw(view, size, 10.0, None)
}

fn waits(view: &View) -> bool {
    view.rows.iter().any(|r| matches!(r.control, Control::Keys { waiting: true, .. }))
}

fn hit(drawn: &Drawn, what: Hot) -> Option<Rect> {
    drawn.hits.iter().find(|h| h.what == what).map(|h| h.rect)
}

#[test]
fn nothing_overlaps_and_all_can_be_reached_at_every_size() {
    for size in SIZES {
        for device in DEVICES {
            for (name, page) in PAGES {
                let (view, mut scene) = (page(device), Scene::default());
                assert!(scene.draw(&view, size, 0.016, None).moving, "{name}: it opens");
                let drawn = scene.draw(&view, size, 10.0, None);
                assert_eq!(drawn.moving, waits(&view), "{name} {size:?} {device:?}: still");
                assert!(!drawn.scene.short(), "{name}: every letter");
                let whole = drawn.scene.whole();
                for h in &drawn.hits {
                    assert!(!h.rect.is_empty() && h.rect.cut(whole) == h.rect, "{name} {size:?} {h:?} leaves the picture");
                }
                let texts = &scene.motion.texts;
                for (i, (a, said, px)) in texts.iter().enumerate() {
                    assert!(*px >= 11.99, "{name} {size:?}: {said} in letters of {px}");
                    assert!(a.cut(whole) == *a, "{name} {size:?}: {said} leaves the picture");
                    for (b, other, _) in &texts[i + 1..] {
                        assert!(a.cut(*b).is_empty(), "{name} {size:?} {device:?}: {said:?} {a:?} over {other:?} {b:?}");
                    }
                }
                match (&view.dialog, &view.values) {
                    (Some(q), _) => {
                        assert_eq!(drawn.hits.len(), q.buttons.len(), "a question takes every click");
                        assert!((0..q.buttons.len()).all(|i| hit(&drawn, Hot::Button(i)).is_some()));
                    }
                    (_, Some(v)) => {
                        assert!(drawn.hits.iter().all(|h| matches!(h.what, Hot::Value(_))), "the opened list takes every click");
                        assert!(hit(&drawn, Hot::Value(v.at)).is_some() && hit(&drawn, Hot::Value(v.set)).is_some());
                    }
                    _ => {
                        // The pitch from row to row is under 60 units: the rows in view and no more.
                        let list = scene.motion.list;
                        let rows = drawn.hits.iter().filter(|h| matches!(h.what, Hot::Row(_)));
                        assert!(rows.clone().all(|h| h.rect.cut(list.inset(-30.0, -30.0)) == h.rect));
                        for (i, row) in view.rows.iter().enumerate() {
                            let shown = scene.motion.texts.iter().any(|t| t.1 == row.label && t.0.cut(list) == t.0);
                            assert!(!shown || hit(&drawn, Hot::Row(i)).is_some(), "{name} {size:?}: {} has no hit", row.label);
                            let on = |what| hit(&drawn, what).is_some();
                            if hit(&drawn, Hot::Row(i)).is_some_and(|r| r.h() > 20.0) {
                                assert_eq!(on(Hot::Less(i)) && on(Hot::More(i)), matches!(row.control, Control::Choice { .. }) && !row.off, "{}", row.label);
                                assert_eq!(on(Hot::Press(i)), row.button.is_some(), "{}", row.label);
                            }
                        }
                        assert_eq!((0..view.tabs.len()).filter(|&i| hit(&drawn, Hot::Tab(i)).is_some()).count(), view.tabs.len());
                        assert_eq!(hit(&drawn, Hot::Crumb).is_some(), view.crumb.is_some());
                        for (i, a) in view.actions.iter().enumerate() {
                            assert_eq!(hit(&drawn, Hot::Action(i)).is_some(), a.on, "{}", a.label);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn the_picked_row_is_in_view_wherever_the_cursor_goes() {
    for size in SIZES {
        for page in [picture, controls, start, addon, crowded] {
            let (mut view, mut scene) = (page(Device::Xbox), Scene::default());
            let count = view.rows.len();
            for at in (0..count).chain((0..count).rev()).chain([count - 1, 0, count / 2]) {
                view.cursor = at;
                let drawn = settled(&mut scene, &view, size);
                let r = hit(&drawn, Hot::Row(at)).unwrap_or_else(|| panic!("{size:?}: row {at} is out of view"));
                let whole = (50.0 * look::scale(size)).round();
                assert!(r.h() >= whole && r.cut(scene.motion.list.inset(-1.0, -1.0)) == r, "{size:?}: row {at} {r:?} in {:?}", scene.motion.list);
            }
        }
    }
}

#[test]
fn the_marker_sets_out_at_the_first_draw_after_a_rest() {
    let (mut view, mut scene) = (picture(Device::Xbox), Scene::default());
    settled(&mut scene, &view, [1920, 1080]);
    view.cursor += 1;
    // Ten seconds later: the move begins now, it is not over.
    assert!(scene.draw(&view, [1920, 1080], 10.0, None).moving);
    let mut draws = 0;
    while scene.draw(&view, [1920, 1080], 1.0 / 60.0, None).moving {
        draws += 1;
        assert!(draws < 60, "a second is enough");
    }
    assert!(draws > 5, "{draws} pictures of it");
    // Closed and opened again it comes in anew.
    scene.close();
    let opening = scene.draw(&view, [1920, 1080], 10.0, None);
    assert!(opening.moving && opening.scene.prims[0].from >> 24 < 100, "faint at first");
}

#[test]
fn the_list_is_scrolled_by_hand_until_the_cursor_moves() {
    let size = [1920, 1080];
    let (mut view, mut scene) = (View { cursor: 0, ..picture(Device::Keyboard) }, Scene::default());
    let first = hit(&settled(&mut scene, &view, size), Hot::Row(0)).unwrap();
    let bar = scene.draw(&view, size, 0.0, None).hits.iter().find_map(|h| if let Hot::Bar { y0, y1 } = h.what { Some([y0, y1]) } else { None });
    assert!(bar.is_some_and(|[a, b]| b - a > 300.0), "{bar:?}");
    scene.scroll(3.0);
    let drawn = settled(&mut scene, &view, size);
    assert!(hit(&drawn, Hot::Row(0)).is_none_or(|r| r.h() < first.h()), "it left the list");
    // Past the end it stays at the end, and the way back is not longer for it.
    scene.scroll(500.0);
    let end = settled(&mut scene, &view, size);
    assert!(hit(&end, Hot::Row(view.rows.len() - 1)).is_some_and(|r| r.h() == first.h()));
    let last = scene.scrolled.unwrap();
    scene.scroll(-1.0);
    settled(&mut scene, &view, size);
    assert!((scene.scrolled.unwrap() - (last - look::HEIGHTS.pitch())).abs() < 1.0);
    scene.scroll_to(0.0);
    assert_eq!(hit(&settled(&mut scene, &view, size), Hot::Row(0)), Some(first));
    scene.scroll_to(1.0);
    settled(&mut scene, &view, size);
    // The cursor moves: the list goes to it.
    view.cursor = 1;
    let back = settled(&mut scene, &view, size);
    assert!(scene.scrolled.is_none() && hit(&back, Hot::Row(1)).is_some_and(|r| r.h() == first.h()));
    // Under the mouse the rows stand still, also at the list's edge.
    view.cursor = 0;
    let still = settled(&mut scene, &view, size);
    let (at, low) = still.hits.iter().filter_map(|h| if let Hot::Row(i) = h.what { Some((i, h.rect)) } else { None }).next_back().unwrap();
    view.cursor = at;
    let over = Some([low.center()[0], low.y0 + 2.0]);
    scene.draw(&view, size, 0.016, over);
    assert_eq!(hit(&scene.draw(&view, size, 10.0, over), Hot::Row(at)), Some(low));
}

#[test]
fn a_mouse_lights_what_it_is_over() {
    let size = [1920, 1080];
    let (view, mut scene) = (picture(Device::Keyboard), Scene::default());
    let still = settled(&mut scene, &view, size);
    for what in [Hot::Row(3), Hot::Less(5), Hot::Tab(2), Hot::Action(0)] {
        let over = hit(&still, what).unwrap_or_else(|| panic!("{what:?}")).center();
        let lit = scene.draw(&view, size, 10.0, Some(over));
        assert!(lit.scene.prims != still.scene.prims, "{what:?}");
    }
    // Not what a question covers.
    let view = question(Device::Keyboard);
    let still = settled(&mut scene, &view, size);
    assert_eq!(scene.draw(&view, size, 10.0, Some([60.0, 60.0])).scene.prims, still.scene.prims);
}

#[test]
fn the_tabs_stand_in_the_middle_of_the_picture() {
    for size in SIZES {
        let (view, mut scene) = (picture(Device::Xbox), Scene::default());
        let drawn = settled(&mut scene, &view, size);
        let tabs = drawn.hits.iter().filter(|h| matches!(h.what, Hot::Tab(_)));
        let (x0, x1) = tabs.fold((f32::MAX, 0.0f32), |(a, b), h| (a.min(h.rect.x0), b.max(h.rect.x1)));
        let off = (x0 + x1 - size[0] as f32) / 2.0;
        // On the narrowest the word mark is in the way.
        assert!(if size[0] > 1024 { off.abs() <= 1.0 } else { off > 0.0 }, "{size:?}: {off}");
    }
}

#[test]
fn a_note_comes_and_goes() {
    let (mut view, mut scene) = (addons(Device::Xbox), Scene::default());
    let with = settled(&mut scene, &view, [1920, 1080]).scene.prims.len();
    view.note = None;
    assert!(scene.draw(&view, [1920, 1080], 1.0, None).moving, "it fades");
    let without = settled(&mut scene, &view, [1920, 1080]);
    assert!(!without.moving && without.scene.prims.len() < with);
}

#[test]
fn pictures_of_the_menu() {
    let one = |name: &str, view: View, size: [u32; 2]| {
        let mut scene = Scene::default();
        let still = settled(&mut scene, &view, size);
        assert!(still.scene.prims.len() > 200, "{name}");
        crate::soft::keep(&format!("menu-{name}-{}", size[0]), &still.scene);
    };
    use Device::*;
    one("start", start(Xbox), [1920, 1080]);
    one("start", start(Keyboard), [3440, 1440]);
    one("start", View { cursor: 1, ..start(PlayStation) }, [1280, 720]);
    one("picture", picture(Xbox), [1920, 1080]);
    one("picture", picture(Keyboard), [1280, 720]);
    one("picture", picture(PlayStation), [1024, 768]);
    one("picture", picture(Keyboard), [4296, 1800]);
    one("picture", View { cursor: 16, ..picture(Keyboard) }, [3840, 2160]);
    one("addons", addons(PlayStation), [1920, 1080]);
    one("addons", addons(Keyboard), [5120, 1440]);
    one("addon", addon(Xbox), [1920, 1200]);
    one("controls", controls(Keyboard), [2560, 1440]);
    one("controls", controls(Keyboard), [1366, 768]);
    one("question", question(Xbox), [1920, 1080]);
    one("question", question(Keyboard), [1024, 768]);
    one("values", opened(Keyboard), [1920, 1080]);
    one("values", opened(Xbox), [1280, 720]);
    one("crowded", crowded(Keyboard), [1024, 768]);
    one("crowded", crowded(Xbox), [1920, 1080]);
}

#[test]
fn a_button_and_a_slider_show_how_they_stand() {
    use crate::parts::{self, Push};
    let r = Rect::at(20.0, 20.0, 200.0, 40.0);
    let button = |push, lit| {
        let mut d = Draw::new([300, 100]);
        parts::button(&mut d, r, push, lit, 1.0);
        d.prims
    };
    let all: Vec<_> = [Push::Plain, Push::Main, Push::Danger].into_iter().flat_map(|p| [button(p, false), button(p, true)]).collect();
    for (i, one) in all.iter().enumerate() {
        assert!(all[i + 1..].iter().all(|other| other != one), "{i}");
    }
    // The knob, drawn last, stands at the share.
    let knob = |share| {
        let mut d = Draw::new([300, 100]);
        parts::slider(&mut d, r, share, true, 1.0);
        let [x0, _, x1, _] = d.prims.last().unwrap().rect;
        (x0 + x1) / 2.0
    };
    assert_eq!([0.0, 0.5, 1.0, 7.0].map(knob), [20.0, 120.0, 220.0, 220.0]);
}
