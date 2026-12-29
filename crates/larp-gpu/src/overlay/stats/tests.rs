use super::*;

/// F3 goes round; a benchmark shows all of it for its own length, whatever is pressed meanwhile.
#[test]
fn a_benchmark_shows_all_and_gives_back_what_was() {
    for (said, mode) in [
        (None, Mode::Off),
        (Some("0"), Mode::Off),
        (Some("1"), Mode::Standard),
        (Some("minimal"), Mode::Minimal),
        (Some(" standard "), Mode::Standard),
        (Some("full"), Mode::Full),
    ] {
        assert_eq!(Choice::asked(said).shown(), mode, "{said:?}");
    }
    let mut c = Choice::asked(None);
    c.press();
    assert_eq!(c.shown(), Mode::Minimal);
    // (Asked for twice: at launch and by its start.)
    c.bench(true);
    c.bench(true);
    assert_eq!(c.shown(), Mode::Full);
    c.press();
    assert_eq!(c.shown(), Mode::Off);
    c.bench(true);
    assert_eq!(c.shown(), Mode::Off, "put away for the rest of it");
    c.bench(false);
    assert_eq!(c.shown(), Mode::Minimal);
    c.bench(false);
    assert_eq!(c.shown(), Mode::Minimal);
    for m in MODES {
        assert_eq!(MODES[m as usize], m);
    }
}

/// The ring gives the last frames, newest first, as many as the span holds, and all but its oldest when it is full.
#[test]
fn the_ring_keeps_the_last_frames() {
    for _ in 0..200 {
        frame(20_000);
    }
    frame(5_000);
    let second: Vec<f32> = last(1000.0).collect();
    assert_eq!(second[0], 5.0);
    assert!(second[1..].iter().all(|&ms| ms == 20.0));
    // 5 ms and 50 times 20 ms are the first to pass a second.
    assert_eq!(second.len(), 51);
    for _ in 0..KEPT {
        frame(1_000);
    }
    assert_eq!(last(f64::INFINITY).count(), KEPT - 64);
    assert!(last(f64::INFINITY).all(|ms| ms == 1.0));
    assert_eq!(last(MINUTE_MS).count(), KEPT - 64);
}

#[test]
fn the_seconds_figures_come_back() {
    let s = Second { card_busy: 97.5, stood_ms: 3.25, copied_mb: 1.5, draws: 6120.0, skipped: 0.0 };
    second(s);
    assert_eq!(last_second(), Some(s));
}

/// The lows are the mean of the slowest frames as a rate, and not said of too few.
#[test]
fn the_minutes_figures() {
    let mut ms = vec![10.0f32; 1000];
    (ms[3], ms[500]) = (100.0, 60.0);
    for slow in &mut ms[600..608] {
        *slow = 30.0;
    }
    let m = Minute::of(&mut ms).unwrap();
    assert_eq!((m.min, m.max, m.p99), (10.0, 100.0, Some(30.0)));
    // The ten slowest: 100, 60 and eight of 30 are 400 ms.
    assert!((m.low1.unwrap() - 25.0).abs() < 1e-3 && (m.low01.unwrap() - 10.0).abs() < 1e-3, "{m:?}");
    assert!((m.avg - (990.0 * 10.0 + 400.0) / 1000.0).abs() < 1e-3);
    let few = Minute::of(&mut [20.0; 99]).unwrap();
    assert_eq!((few.p99, few.low1, few.low01, few.avg), (None, None, None, 20.0));
    assert_eq!(Minute::of(&mut []), None);
}

/// What holds the frames back, by the rule's words.
#[test]
fn what_holds_a_frame_back() {
    let limits = [Some(1000.0 / 144.0), Some(1000.0 / 60.0)];
    assert_eq!(bound(24.0, 99.0, 0, limits), Some(Bound::Card));
    assert_eq!(bound(24.0, 70.0, 0, limits), Some(Bound::Processor));
    assert_eq!(bound(16.7, 60.0, 0, limits), Some(Bound::Display), "the title's own rate");
    assert_eq!(bound(6.9, 60.0, 0, limits), Some(Bound::Display), "the display's");
    assert_eq!(bound(13.9, 60.0, 1, limits), Some(Bound::Display), "two pictures a frame at the display's");
    assert_eq!(bound(13.9, 60.0, 0, limits), Some(Bound::Processor));
    assert_eq!(bound(16.7, 98.0, 0, limits), Some(Bound::Card), "it has no time left");
    assert_eq!(bound(24.0, 40.0, 0, [None, None]), Some(Bound::Processor));
    assert_eq!(bound(0.0, 0.0, 0, limits), None);
}

/// The parts make up all that is used, whatever the account names.
#[test]
fn the_pools_make_up_what_is_used() {
    let gb = 1u64 << 30;
    let sum = |of: &[Part]| of.iter().map(|p| p.size).sum::<f64>();
    let of = pools(&[("streamed textures", 3 * gb), ("upload", 1 << 20), ("buffer objects", 2 * gb), ("heaps' free space", gb / 2)], 7 * gb);
    assert_eq!(sum(&of), (7 * gb) as f64);
    let names: Vec<&str> = of.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Streamed textures", "Buffer objects", "Heaps' free space", "Other"], "the small one is with the rest");
    assert_eq!(of[3].text, "1.5 GB");
    assert!(of[3].rest && !of[0].rest);
    // More pools than there is room for: the smallest are with the rest.
    let many: Vec<(String, u64)> = (1..=20).map(|i| (format!("pool {i}"), i * gb / 8)).collect();
    let many: Vec<(&str, u64)> = many.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    let used = many.iter().map(|p| p.1).sum::<u64>();
    let of = pools(&many, used);
    assert_eq!((of.len(), sum(&of)), (PARTS_MOST + 1, used as f64));
    // An account ahead of Windows' figure (memory not in use yet) has no rest.
    assert!(pools(&[("upload", gb)], gb / 2).iter().all(|p| !p.rest));
}

#[test]
fn figures_as_they_are_written() {
    assert_eq!([0, 999, 1000, 35_738, 1_234_567].map(grouped), ["0", "999", "1,000", "35,738", "1,234,567"]);
    assert_eq!((size(970 << 20), size(3277 << 20)), ("970 MB".to_owned(), "3.2 GB".to_owned()));
    assert_eq!(busy([0, 0, 0], [60, 80, 20]), Some(40.0));
    assert_eq!(busy([5, 5, 5], [5, 5, 5]), None, "no time between");
    let told = |r: sensors::Reading| card_lines(&r).into_iter().map(|l| format!("{} {}", l.name, l.value)).collect::<Vec<_>>();
    let all = sensors::Reading {
        clock_mhz: Some(2565.0),
        celsius: Some(60.0),
        watts: Some(298.4),
        watts_most: Some(600.0),
        fan_percent: Some(33.0),
        ..Default::default()
    };
    assert_eq!(told(all), ["Clock 2,565 MHz", "Temperature 60 °C", "Power 298 / 600 W", "Fan 33 %"]);
    let other = sensors::Reading { power_percent: Some(48.6), fan_rpm: Some(1210.0), ..Default::default() };
    assert_eq!(told(other), ["Power 49 %", "Fan 1,210 rpm"]);
    assert_eq!(told(sensors::Reading::default()), [""; 0]);
}

/// The stats stand clear of the open Z-ROX menu and say what they cover, at every size the menu offers.
#[test]
fn the_stats_stand_beside_the_menu() {
    let figures = Figures::default();
    for size in [[1280, 720], [1920, 1080], [3440, 1440], [3840, 2160], [5120, 1440]] {
        for mode in [Mode::Minimal, Mode::Standard, Mode::Full] {
            let (scene, (home, foot, w, h)) = place(mode, &figures, size);
            assert_eq!([w, h], size);
            assert!(foot <= (h as f32 * super::super::MAP_TOP) as u32 && home < w / 2, "{size:?} {mode:?}: {home}, {foot}");
            assert!(!scene.prims.is_empty());
        }
    }
}

/// What a refresh costs the stats' thread on this PC, measuring and drawing, by mode; and that what it measures is there
/// (`cargo test -p larp-gpu --lib -- --ignored --nocapture what_a_refresh_costs`).
#[test]
#[ignore = "a measurement"]
fn what_a_refresh_costs() {
    crate::host::host().expect("a card");
    for i in 0..9000 {
        TIMES[i].store(15_000 + (i as u32 * 7919) % 3000, Ordering::Relaxed);
    }
    FRAMES.store(9000, Ordering::Release);
    second(Second { card_busy: 97.5, stood_ms: 3.25, copied_mb: 1.5, draws: 6120.0, skipped: 0.0 });
    let cost = |mode: Mode, slow: bool| {
        let mut watch = Watch::default();
        watch.begin();
        std::thread::sleep(Duration::from_millis(120));
        watch.look(mode);
        let (mut measured, mut drawn, mut shapes) = (Vec::new(), Vec::new(), 0);
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(20));
            watch.slow = watch.slow.filter(|_| !slow);
            if !slow {
                watch.slow = Some((Instant::now(), mode));
            }
            FRAMES.fetch_add(1, Ordering::Relaxed);
            let began = Instant::now();
            watch.look(mode);
            measured.push(began.elapsed().as_micros());
            let began = Instant::now();
            let (scene, _) = place(mode, &watch.figures, [3440, 1440]);
            drawn.push(began.elapsed().as_micros());
            shapes = scene.prims.len();
        }
        measured.sort_unstable();
        drawn.sort_unstable();
        println!(
            "{} ({}): measuring {} us (longest {}), drawing {} us (longest {}), {shapes} shapes of 80 bytes",
            mode.name(),
            if slow { "once a second" } else { "every refresh" },
            measured[20],
            measured[39],
            drawn[20],
            drawn[39]
        );
        watch.figures
    };
    for mode in [Mode::Minimal, Mode::Standard, Mode::Full] {
        cost(mode, false);
        cost(mode, true);
    }
    let f = cost(Mode::Full, true);
    println!("{f:#?}");
    let began = Instant::now();
    println!("the driver's latency report: {:?} in {} us", crate::reflex::latency(), began.elapsed().as_micros());
    assert!(f.frame.native_fps.is_some() && f.frame.low01_fps.is_some() && f.frame.refresh_hz.is_none());
    assert!(!f.processor.threads.is_empty() && f.processor.process.is_some() && f.processor.system.is_some());
    assert!(!f.card.name.is_empty() && !f.card.lines.is_empty() && f.memory.ram.share.is_some() && f.memory.vram.share.is_some());
    assert_eq!(f.memory.pools_of.0, f.memory.pools.iter().map(|p| p.size).sum::<f64>());
    larp_ui::soft::keep("stats-of-this-pc", &place(Mode::Full, &f, [2560, 1440]).0);
    // Opening, closing and leaving the ring as the other tests expect it.
    FRAMES.store(0, Ordering::Release);
}
