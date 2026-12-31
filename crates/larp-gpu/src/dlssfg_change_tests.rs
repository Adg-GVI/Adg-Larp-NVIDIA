//! C3HUNT: a change from FSR frame generation to XeSS and back, through the host's own present
//! (`Host::present`) with its swap chains, on the card and a window of the tests' own, without the title:
//! docs/topics/xess-frame-generation.md "Changing in play".

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_COMMON;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R16G16_FLOAT, DXGI_FORMAT_R32_FLOAT};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};

use super::*;
use crate::resource::HostTexture;
use crate::trial::Name;
use crate::xess::tests as window;

const SIZE: [u32; 2] = [window::W as u32, window::H as u32];
const HALF: [u32; 2] = [SIZE[0] / 2, SIZE[1] / 2];
const CAMERA: Camera = Camera {
    matrix: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
    near: 0.1,
    far: 1000.0,
    fov_degrees: 60.0,
    aspect: 16.0 / 9.0,
};

/// The last word of a child that saw all it looked for.
const SEEN: &str = "every change seen";

/// A child's own folder, beside this program: Streamline's plugins, and the trial's file.
fn folder(kind: &str) -> PathBuf {
    std::env::current_exe().expect("this program").with_file_name(format!("change-tests-{kind}"))
}

/// Runs the ignored test `name` in a process of its own (the host device, the libraries and the
/// steady-frames gate are a process's), which ends itself after its last word.
fn alone(name: &str, kind: &str) {
    let _one = held(&window::ONE);
    let out = std::process::Command::new(std::env::current_exe().expect("this program"))
        .arg(format!("dlssfg::change_tests::{name}"))
        .args(["--exact", "--ignored", "--nocapture", "--test-threads", "1"])
        .output()
        .expect("run");
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(folder(kind));
    // Kept beside this program: what each change took, which `Build.ps1` does not print.
    let _ = std::fs::write(folder(kind).with_extension("txt"), &text);
    println!("{text}");
    assert!(out.status.success() && text.contains(SEEN), "{}: {text}", out.status);
}

/// The swap chain is the system's, presented from the graphics queue.
#[test]
fn fsr_goes_on_until_xess_has_the_swap_chain() {
    alone("plain_child", "plain");
}

/// As in the game: Streamline's proxy, presented from the present queue.
#[test]
fn fsr_goes_on_until_xess_has_the_swap_chain_with_streamline() {
    alone("streamline_child", "streamline");
}

#[test]
#[ignore = "a process of its own: fsr_goes_on_until_xess_has_the_swap_chain"]
fn plain_child() {
    changes("plain");
}

#[test]
#[ignore = "a process of its own: fsr_goes_on_until_xess_has_the_swap_chain_with_streamline"]
fn streamline_child() {
    changes("streamline");
}

/// Prints the layer's lines, as the log has them.
struct Lines;
struct Line(String);

impl tracing::field::Visit for Line {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let _ = match field.name() {
            "message" => write!(self.0, "{value:?} "),
            name => write!(self.0, "{name}={value:?} "),
        };
    }
}

impl tracing::Subscriber for Lines {
    fn enabled(&self, m: &tracing::Metadata<'_>) -> bool {
        *m.level() <= tracing::Level::INFO
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = Line(String::new());
        event.record(&mut line);
        println!("  {} {}", event.metadata().level(), line.0);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// The title as far as its presents go: ticks, frames with an upscaler's inputs, presents.
struct Game {
    host: &'static Host,
    picture: HostTexture,
    copies: Arc<InputCopies>,
    presents: u64,
    last: Instant,
}

/// One present.
#[derive(Clone, Copy, Debug)]
struct At {
    /// Frames FSR generated to it, and XeSS to the one before it (its library says so then).
    fsr: u64,
    xess: u64,
    /// XeSS has the swap chain.
    live: bool,
    /// Since the present before it, and what the call took of that.
    gap: Duration,
    took: Duration,
}

fn made(format: DXGI_FORMAT, [width, height]: [u32; 2], state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(width),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    texture(&desc, state).expect("a texture")
}

impl Game {
    fn new(host: &'static Host) -> Game {
        let copies = InputCopies {
            depth: made(DXGI_FORMAT_R32_FLOAT, HALF, INPUT_REST),
            vectors: made(DXGI_FORMAT_R16G16_FLOAT, HALF, INPUT_REST),
            made_for: [(0, 0, 0); 2],
        };
        Game {
            host,
            picture: HostTexture::at_display(made(DXGI_FORMAT_R8G8B8A8_UNORM, SIZE, D3D12_RESOURCE_STATE_COMMON)),
            copies: Arc::new(copies),
            presents: 0,
            last: Instant::now(),
        }
    }

    /// The next frame, some 16 ms of the title's own work after the last.
    fn frame(&mut self) -> At {
        use crate::reflex as game;
        crate::trial::frame();
        game::tick_begin();
        game::frame_built();
        game::tick_end();
        game::frame_posted(0);
        std::thread::sleep(Duration::from_millis(16));
        game::submit_begin();
        let number = game::present_begin();
        *held(&SUBMITTED) = Some(Inputs {
            copies: self.copies.clone(),
            render: HALF,
            vectors_size: HALF,
            vectors_scale: [1.0; 2],
            jitter: [0.0; 2],
            reset: false,
            planes: [CAMERA.near, CAMERA.far],
            fov: CAMERA.fov_degrees.to_radians(),
            depth_inverted: true,
            vectors_jittered: false,
            vectors_at_output: false,
            camera: Some(CAMERA),
        });
        let generated = || [Generator::Fsr, Generator::Xess].map(|g| GENERATED[g.index()].load(Relaxed));
        let (before, metered, called) = (generated(), crate::host::METERED_US.load(Relaxed), Instant::now());
        assert!(self.host.present(&self.picture, &[], self.presents, 0, 0).is_some(), "not presented");
        let took = called.elapsed();
        let now = Instant::now();
        let gap = now - std::mem::replace(&mut self.last, now);
        game::present_end(number);
        window::pump();
        self.presents += 1;
        // The host's meter goes on over every change of the swap chain.
        let metered = Duration::from_micros(crate::host::METERED_US.load(Relaxed) - metered);
        if self.presents > 1 {
            let apart = metered.abs_diff(gap);
            assert!(apart < Duration::from_millis(50), "the meter has {metered:?} of the {gap:?} between two presents");
        }
        let after = generated();
        At { fsr: after[0] - before[0], xess: after[1] - before[1], live: crate::xess::live(), gap, took }
    }

    /// Frames until one that is `done`, that one too.
    fn until(&mut self, what: &str, done: impl Fn(&At) -> bool) -> Vec<At> {
        let begun = Instant::now();
        let mut all = Vec::new();
        loop {
            let at = self.frame();
            all.push(at);
            if done(&at) {
                return all;
            }
            assert!(begun.elapsed() < Duration::from_secs(90), "{what}: not in 90 s; the last {at:?}; {}", status());
        }
    }

    /// FSR generates, steadily.
    fn fsr(&mut self) {
        ask_generator(Some(2));
        let back = self.until("FSR generates", |at| at.fsr != 0);
        println!("FSR generates from present {}; the longest gap {:.0?}", back.len(), longest(&back));
        for n in 0..10 {
            assert_eq!(self.frame().fsr, 1, "FSR's {n}th present after");
        }
    }

    /// A still of the finished screen (docs/topics/live.md "The dev build") while frames are generated: it is of the very next
    /// present, and the generation goes on behind it. FSR's gives that one frame up; XeSS's has nothing to do with it.
    #[cfg(feature = "monitors")]
    fn screen(&mut self, by: Generator) {
        use crate::livefeed::{Still, ask_still, screen_of};
        assert!(ask_still(Still { id: 1, part: [0.0, 0.0, 1.0, 1.0], size: [0; 2], interface: false, screen: true }));
        let number = self.presents;
        let at = self.frame();
        assert_eq!(screen_of(), Some(number), "no still of the screen under {by:?}: {at:?}");
        let after: Vec<At> = (0..4).map(|_| self.frame()).collect();
        println!("a still of the screen under {by:?}: {at:?}, then {after:?}");
        let made = |at: &At| if by == Generator::Fsr { at.fsr } else { at.xess };
        assert_eq!(made(&at), u64::from(by == Generator::Xess), "{at:?}");
        assert!(after.iter().all(|at| made(at) == 1), "{after:?}");
        assert_eq!(screen_of(), Some(number), "one present each time it is asked for");
    }

    /// From FSR, XeSS asked for and taken back while its pipelines are being compiled: the longest any
    /// present took until they are gone. FSR generates to every one of them if it `goes_on`.
    fn taken_back(&mut self, goes_on: bool) -> Duration {
        ask_generator(Some(3));
        let few: Vec<At> = (0..6).map(|_| self.frame()).collect();
        ask_generator(Some(2));
        let mut back: Vec<At> = Vec::new();
        while back.iter().map(|at| at.gap).sum::<Duration>() < Duration::from_secs(5) {
            back.push(self.frame());
        }
        let most = back.iter().map(|at| at.took).max().unwrap_or_default();
        println!("asked for in {} presents and taken back: of the {} after them the longest took {most:.1?}", few.len(), back.len());
        assert!(few.iter().chain(&back).all(|at| !at.live), "{few:?} {back:?}");
        assert!(!goes_on || few.iter().chain(&back).all(|at| at.fsr == 1), "{few:?} {back:?}");
        most
    }

    /// From FSR to XeSS: until XeSS has the swap chain, FSR generates to every present if it `goes_on`,
    /// and to none if not. How many presents that took.
    fn to_xess(&mut self, goes_on: bool) -> usize {
        ask_generator(Some(3));
        let all = self.until("XeSS generates", |at| at.xess != 0);
        let chain = all.iter().position(|at| at.live).expect("its swap chain before its first frame");
        let by_fsr = all[..chain].iter().filter(|at| at.fsr == 1).count();
        let waited: Duration = all[..chain].iter().map(|at| at.gap).sum();
        println!(
            "to XeSS (FSR goes on: {goes_on}): {chain} presents in {waited:.2?} before its swap chain, FSR generated to {by_fsr}; \
             the change itself {:.0?}; its first frame {} presents after; the longest gap {:.0?}",
            all[chain].gap,
            all.len() - chain,
            longest(&all)
        );
        assert_eq!(by_fsr, if goes_on { chain } else { 0 }, "{all:?}");
        let taking = held(&TAKING);
        let t = taking.as_ref().expect("the change is counted");
        let counted = (t.went_on as usize, t.without as usize, t.on_it as usize, t.said);
        let (went_on, without) = if goes_on { (chain, 0) } else { (0, chain) };
        assert_eq!(counted, (went_on, without, all.len() - chain, true), "the line's counts");
        chain
    }
}

fn longest(all: &[At]) -> Duration {
    all.iter().map(|at| at.gap).max().unwrap_or_default()
}

/// Ends this process with `code`, without the libraries' own end.
fn end(code: u32) -> ! {
    let _ = std::io::stdout().flush();
    // SAFETY: this process.
    unsafe { TerminateProcess(GetCurrentProcess(), code) };
    unreachable!()
}

fn changes(kind: &str) {
    let own = folder(kind);
    std::fs::create_dir_all(&own).expect("a folder");
    let (deps, trial) = (larp_testkit::deps(), own.join("trial.txt"));
    let streamline = if kind == "streamline" { deps.join("streamline-v2.14.16/bin/x64") } else { own.join("none") };
    let set = [
        ("LARP_FSR_PATH", deps.join("fsr-sdk-2.4.0/signedbin")),
        ("LARP_XESS_PATH", deps.join("xess-sdk-3.0.2/bin")),
        ("LARP_STREAMLINE_DIR", streamline),
        ("LARP_CACHE_DIR", own.clone()),
        ("LARP_TRIAL", trial.clone()),
        // XeSS's pipelines are compiled anew each time, as at its first time in a game.
        ("LARP_DRIVER_CACHE", "off".into()),
    ];
    for (name, value) in set {
        // SAFETY: the one test of this process, before anything reads them.
        unsafe { std::env::set_var(name, value) };
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(300));
        println!("not done in 300 s: {}", status());
        end(3);
    });
    tracing::subscriber::set_global_default(Lines).expect("the only one");
    let _window = window::window();
    let host = crate::host::host().expect("a host device");
    assert_eq!(crate::streamline::active(), kind == "streamline");
    set_camera_source(|| Some(CAMERA));
    let lines = prepare();
    assert!(can(Generator::Fsr) && can(Generator::Xess), "{lines:?}");
    ask(1);
    let mut game = Game::new(host);

    game.fsr();
    #[cfg(feature = "monitors")]
    game.screen(Generator::Fsr);
    let held_for = game.taken_back(true);
    assert!(held_for < Duration::from_millis(500), "a present waits for the end of a compile nobody asks for: {held_for:?}");
    game.fsr();

    let first = game.to_xess(true);
    assert!(first > 0, "nothing to wait for: this shows nothing of what goes on meanwhile");
    #[cfg(feature = "monitors")]
    game.screen(Generator::Xess);
    game.fsr();
    game.to_xess(true);
    game.fsr();
    // The switch gives what was before: FSR off as XeSS is asked for, and a present held as it is taken back.
    std::fs::write(&trial, "fsrgoeson=0\n").expect("the trial's file");
    game.until("the trial is taken", |_| !crate::trial::on(Name::FsrGoesOn, true));
    game.to_xess(false);
    game.fsr();
    let held_for = game.taken_back(false);
    assert!(held_for > Duration::from_millis(500), "the switch does nothing: {held_for:?}");
    game.fsr();
    ask(0);
    let plain: Vec<At> = (0..5).map(|_| game.frame()).collect();
    assert!(plain.iter().all(|at| (at.fsr, at.xess, at.live) == (0, 0, false)), "{plain:?}");
    // SAFETY: a plain query.
    unsafe { host.device.GetDeviceRemovedReason() }.expect("the device is there");
    println!("{SEEN}");
    end(0);
}
