//! `larp`: the command-line front end.
//!
//! Every command reads the user's own files and writes only to stdout or to
//! the user's cache directory (outside the repository).

// (A diagnostics build keeps the counting allocator of `larp-gpu`, `copystat.rs`.)
#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static HEAP: heap::Heap = heap::Heap;

mod addons; // C3MENU3
mod agility;
mod census;
// C3OPEN: the game apart from its console's window.
mod console;
mod copyback;
mod hair; // C3LMB
#[cfg(not(feature = "diagnostics"))]
mod heap; // C3LMB
mod heap_events;
mod hooks;
mod inspect;
mod mips;
mod pieces;
// (ours, C3RELEASE) No arguments: the release package's play, folders asked at the first start.
mod play;
mod run;
mod shader;
// C3SIXTY: the frame throttle timed (`LARP_SIXTY`).
mod sixty;
mod subrender;
// C3HANG: the title's entity map looked up without a hang.
mod titlefix;
mod no_model; // C3LIGHT
mod own_size; // C3LIGHT
mod water_glass; // C3LIGHT
mod phone_exposure; // C3LIGHT
mod translate;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "larp",
    version,
    about = "Run an Xbox Series title natively on Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the game directory
    /// (`LARP_GAME_DIR`).
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`LARP_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// The console model the title sees (device type, memory). Without
        /// it, settings.ini's `console` (the F10 menu's Console profile, or
        /// `LARP_CONSOLE`), else Series X.
        #[arg(long, value_enum)]
        console: Option<Console>,
        /// The title's budget for streamed memory (texture levels and
        /// geometry) in MB, in place of the one it sets for the console it
        /// sees: for a card with less memory than that console. Lower
        /// only; the title drops levels to fit.
        #[arg(long, value_name = "MB")]
        stream_budget: Option<u64>,
        /// The budget of the card's memory the layer goes by, in MB, in
        /// place of the system's where it is lower: for a card other
        /// programs share, or to run as a smaller card.
        #[arg(long, value_name = "MB")]
        card_budget: Option<u64>,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show the paths the environment gives (`LARP_GAME_DIR`,
    /// `LARP_CACHE_DIR`, `LARP_DATA_DIR`) and check them.
    Config,
    /// Put NVIDIA's shader heap setting into this program's driver profile
    /// (`larp-gpu` `nvprofile.rs`). Exit code 0 set, 1 failed, 2 needs
    /// administrator rights, 3 nothing to do here.
    Nvprofile,
    /// Choose the game, data and cache folders again (`larp-folders.ini` beside the program),
    /// as at the first start of `larp` with no arguments, then play.
    Setup,
    /// Says where your Spotify is set up: in the game, F10, Addons, Spotify.
    Spotify {
        /// What older versions took (`--first`, `--search`). A start file that still asks at every start is told nothing.
        #[arg(hide = true, trailing_var_arg = true, allow_hyphen_values = true)]
        old: Vec<String>,
    },
    /// C3NORT: print the default adapter's DirectX ray-tracing tier (`rt-tier 11` for 1.1).
    /// The run asks it in a process of its own before the title starts (`run.rs` `card_tier`).
    #[command(hide = true)]
    RtTier,
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

/// The collecting build of a profile-guided one (`probes/Build.ps1
/// -Collect`: `--cfg larp_pgo` with `-Cprofile-generate`; docs/topics/lmb-ports.md
/// "Built from a profile"). The title's end is a `TerminateProcess`, which
/// skips LLVM's write at exit, so the counters are written every 20 s.
/// A write first adds what the file holds to the counters (rustc's file name
/// has LLVM's `%m`, which merges), so they begin again at 0 after each: until
/// 2026-12-27 they did not, and every write doubled all that was counted before it.
#[cfg(larp_pgo)]
fn profile_writes() {
    unsafe extern "C" {
        fn __llvm_profile_write_file() -> i32;
        fn __llvm_profile_reset_counters();
    }
    let writes = || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(20));
            // SAFETY: LLVM's profile runtime, linked in by -Cprofile-generate; no arguments. Counters other threads
            // count meanwhile are read as they stand.
            let code = unsafe { __llvm_profile_write_file() };
            if code == 0 {
                // SAFETY: as above; what other threads count between the two calls is lost.
                unsafe { __llvm_profile_reset_counters() };
            }
            tracing::info!(code, "pgo: the profile's counters are written");
        }
    };
    let _ = std::thread::Builder::new().name("larp-pgo".into()).spawn(writes);
}

fn main() -> Result<()> {
    larp_core::logging::init();
    #[cfg(larp_pgo)]
    profile_writes();
    larp_tracy::thread_name("larp-main");
    larp_tracy::wait_for_profiler();
    // (ours, C3RELEASE) A double click: the play, with the folders of `larp-folders.ini`.
    if std::env::args_os().len() == 1 {
        if let Some(code) = console::apart() {
            std::process::exit(code);
        }
        return keep_window(play::run());
    }
    let cli = Cli::parse();
    if matches!(&cli.command, Command::Run { execute: true, .. } | Command::Setup)
        && let Some(code) = console::apart()
    {
        std::process::exit(code);
    }
    match cli.command {
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
        } => {
            // `LARP_VIEW_LIMIT=<null slot>`: translate as on a host whose view heap is capped
            // there, with the end of the title's slots that follows from it.
            if let Some(n) = std::env::var("LARP_VIEW_LIMIT").ok().and_then(|v| v.parse().ok()) {
                larp_hle::translate_as_host(n);
            }
            translate::run(paths, validate, pipelines, list, jobs)
        }
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            console,
            stream_budget,
            card_budget,
            title_args,
        } => run::run(&exe, unimplemented, strict, execute, console, stream_budget, card_budget, &title_args),
        Command::Config => show_config(),
        Command::Nvprofile => std::process::exit(larp_hle::nvprofile::command()),
        Command::Setup => keep_window(play::setup().and_then(|_| play::run())),
        Command::Spotify { old } => {
            if !old.iter().any(|a| a == "--first") {
                println!("Spotify is set up in the game now: press F10 and go to Addons, Spotify.");
            }
            Ok(())
        }
        Command::RtTier => match larp_hle::nort::probe_tier() {
            Ok(tier) => {
                println!("{}{tier}", run::TIER_LINE);
                Ok(())
            }
            Err(e) => Err(anyhow::anyhow!("no D3D12 device on the default adapter: {e}")),
        },
    }
}

/// (ours, C3RELEASE) A play started by a double click ends with its console window: an error is
/// said and the window waits for Enter, so it can be read.
fn keep_window(result: Result<()>) -> Result<()> {
    if let Err(e) = &result {
        eprintln!("\nlarp could not start the game: {e:#}\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    result
}

fn show_config() -> Result<()> {
    let cfg = larp_core::Config::load()?;
    let game = match &cfg.game_dir {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    println!("game_dir    : {game}");
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for p in cfg.game_dir.iter().chain([&cfg.cache_dir, &cfg.data_dir]) {
        if let Err(e) = larp_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

/// Paths given on the command line, or the game directory (`LARP_GAME_DIR`).
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let game = larp_core::Config::load()?.game_dir;
    anyhow::ensure!(game.is_some(), "no paths given and LARP_GAME_DIR is not set");
    Ok(game.into_iter().collect())
}
