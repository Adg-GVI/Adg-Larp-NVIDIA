use std::path::Path;

use anyhow::{Context, Result};

use crate::{Console, Unimplemented};

pub fn run(
    exe: &Path,
    unimplemented: Unimplemented,
    strict: bool,
    execute: bool,
    console: Option<Console>,
    stream_budget: Option<u64>,
    card_budget: Option<u64>,
    title_args: &[String],
) -> Result<()> {
    use std::sync::Arc;
    use larp_hle::{HleResolver, HostPolicy};
    use larp_loader::{BindReport, UnimplementedPolicy, WithTitleDlls};

    // A title that relaunched itself: the old process must be gone first.
    larp_hle::modules::lifecycle::wait_for_previous();
    let cfg = larp_core::Config::load()?;
    let original = std::fs::read(exe).with_context(|| format!("reading {}", exe.display()))?;
    // C3MENU3: the add-ons' switches, and what one links into the title's file (src/addons.rs); the
    // build is still known by the file's own hash.
    let original_hash = blake3::hash(&original);
    let linked = crate::addons::start(&original, &original_hash.to_hex(), &cfg, exe);
    let mut prepared = larp_loader::prepare(linked.as_deref().unwrap_or(&original))?;
    drop(linked);
    prepared.original_hash = original_hash;
    let hash = prepared.original_hash.to_hex();
    match larp_game::identify(&hash) {
        Some(build) => println!("build          {} ({hash})", build.label),
        None => println!("build          unknown ({hash})"),
    }

    let images = cfg.cache_subdir("images")?;
    larp_hle::modules::d3d12x::use_shader_cache(cfg.cache_subdir("shaders")?);
    larp_hle::modules::d3d12x::use_game(exe.to_path_buf());
    // Our replacement shaders, before the title starts.
    larp_hle::modules::d3d12x::shader_replace::open().map_err(anyhow::Error::msg)?;
    // DirectStorage's decoded results, beside the translations.
    larp_hle::modules::dstorage::use_cache(cfg.cache_subdir("dstorage")?);
    let image = larp_loader::load(&prepared, &images)?;
    // The title's watchdog is fed while a draw or dispatch waits for its
    // pipeline (`larp_gpu::pipeline`, "wait for every pipeline").
    if let Some(heartbeat) = larp_loader::watchdog_heartbeat(image.base(), &prepared.original_hash) {
        larp_hle::modules::d3d12x::feed_watchdog_at(heartbeat);
    }
    // The program is mapped from the copy `load` wrote: the file's bytes
    // and their patched copy are not read again, and were held for the
    // whole run (two blocks of 114.7 MB each for the title, in
    // physical memory: one run's memory map).
    drop(prepared);
    drop(original);
    larp_hle::runtime::set_main_image(image.base());
    larp_hle::runtime::set_image_path(image.base(), exe);
    larp_hle::modules::kernel::set_title_args(exe, title_args);
    println!(
        "mapped at      {:#x} (preferred {:#x})",
        image.base(),
        image.info().image_base
    );
    let resolver = HleResolver::new(if strict {
        HostPolicy::none()
    } else {
        HostPolicy::default()
    });
    let wanted = |dll: &str| title_dll(&resolver.host, dll);
    let title_dir = exe.parent().unwrap_or(Path::new("."));
    // A missing manifest leaves id 0 and no storage quota.
    let manifest =
        std::fs::read_to_string(title_dir.join("MicrosoftGame.config")).unwrap_or_default();
    let title = larp_hle::runtime::Title::from_manifest(&manifest);
    let storage = cfg.data_subdir(&format!("{:08X}/storage", title.id))?;
    println!(
        "title          {:08X}, storage {} ({} MB)",
        title.id,
        storage.display(),
        title.storage_bytes >> 20
    );
    // The console's fixed drives: the package as `G:`, temporary files `T:`.
    larp_hle::modules::files::mount_at('G', title_dir);
    let temp = cfg.data_subdir(&format!("{:08X}/temp", title.id))?;
    larp_hle::modules::files::mount_at('T', &temp);
    larp_hle::runtime::set_title(larp_hle::runtime::Title { storage, ..title });
    // The settings file before the console is chosen (C3CONSOLE: its `console`, the F10
    // menu's Console profile) and before the hooks that read it.
    larp_hle::settings::load(larp_hle::runtime::title().settings_file());
    let series_s = match console {
        Some(Console::SeriesS) => true,
        Some(Console::SeriesX) => false,
        None => larp_hle::settings::console_choice().unwrap_or(false),
    };
    larp_hle::console::set(if series_s {
        larp_hle::console::Console::SeriesS
    } else {
        larp_hle::console::Console::SeriesX
    });
    larp_hle::settings::sun_shadows(); // C3LIGHT: by the console's own level where none is named
    println!("console        {}", larp_hle::console::current().name());
    // C3NORT: the title's ray tracing on or off for the run (the F10 menu's Ray tracing),
    // before any program is translated or structure built. A card without ray tracing (below tier
    // 1.1) has the file's value written off (the user, 2026-12-10); the environment still wins.
    let tier = card_tier();
    larp_hle::nort::set_card_tier(tier);
    match tier {
        Some(t) => println!("card rt tier   {}", larp_hle::nort::tier_name(t)),
        None => println!("card rt tier   not read"),
    }
    if larp_hle::nort::card_lacks() {
        larp_hle::settings::ray_tracing_off_for_card();
        if larp_hle::settings::ray_tracing_env() == Some(true) {
            tracing::warn!(
                "ray tracing: LARP_RAY_TRACING=1 on a card without ray-tracing tier 1.1: the trace programs' dispatches \
                 are dropped"
            );
        }
    }
    // Off needs its replacement shaders (`nort::choose`).
    let ray_tracing = larp_hle::nort::choose(larp_hle::settings::ray_tracing_choice().unwrap_or(true));
    larp_hle::nort::set(ray_tracing);
    println!("ray tracing    {}", if ray_tracing { "on" } else { "off (replacement shaders without ray tracing)" });
    larp_hle::cardmem::ask(card_budget.map(|mb| mb << 20));
    let dlls = larp_loader::load_title_dlls(image.info(), title_dir, &images, &wanted)?;
    for (name, dll) in &dlls {
        println!("title dll      {name} at {:#x}", dll.base());
        larp_hle::runtime::set_image_path(dll.base(), &title_dir.join(name));
    }

    let policy = match unimplemented {
        Unimplemented::Trap => UnimplementedPolicy::Trap,
        Unimplemented::Zero => UnimplementedPolicy::ReturnZero,
    };
    let with_dlls = WithTitleDlls {
        inner: &resolver,
        dlls: &dlls,
    };
    let show = |name: &str, report: BindReport| {
        println!(
            "bound          {name}: {} hle, {} host, {} title, {} missing",
            report.hle,
            report.host,
            report.title,
            report.missing.len()
        );
        for m in &report.missing {
            println!("  missing      {}!{}", m.dll, m.symbol);
        }
    };
    for (name, dll) in &dlls {
        show(name, dll.bind_imports(&with_dlls, policy)?);
    }
    let exe_name = exe.file_name().unwrap_or_default().to_string_lossy();
    show(&exe_name, image.bind_imports(&with_dlls, policy)?);
    if !execute {
        println!("not executing (pass --execute to start the title)");
        return Ok(());
    }
    // Which processors title threads run on, before anything starts one.
    larp_hle::modules::placement::start();
    larp_loader::report_crashes();
    // (ours, C3BENCH) Unattended runs: no crash dialog holds a crashed process
    // (VICTORY_NO_CRASH_DIALOG=1), the window in front (VICTORY_WINDOW_FRONT=1).
    larp_hle::bench::start();
    larp_loader::log_crashes_to(temp.with_file_name("crashes.log"));
    larp_hle::modules::kernel::report_host_aborts();
    larp_hle::runtime::use_console_timers();
    // Every thread's stack when the title stops (the stall observer, at its
    // first report; C3ERRORS).
    larp_hle::modules::d3d12x::stacks_at_stall(larp_loader::stack_lines);
    #[cfg(feature = "diagnostics")]
    diagnostics();
    // Before any hook: these aim the title's instructions at moved arrays, and a detour's copy of some would not follow.
    larp_hle::drawnlist::install(&hash, image.base()); // C3CH3
    crate::subrender::recording_threads(&hash, image.base());
    bvh_builder(&image, &hash)?;
    // C3EXTRAS (ours): the screen's shape (before `capacities` sizes the back buffers'
    // block from it), the world clock, the game step's ceiling and the game-speed meter.
    larp_hle::widescreen::patch(image.base());
    larp_hle::gameclock::install(image.base());
    larp_hle::gametime::install(image.base());
    #[cfg(feature = "dev")] // C3GLIDE
    larp_hle::camcuts::install(image.base());
    #[cfg(feature = "dev")] // C3HUNT
    larp_hle::screengrad::install(image.base());
    larp_hle::exposure::install(image.base()); // C3NORT
    // C3NORT: with ray tracing off, the title's own passes without it. C3LIGHT: with it, small static things stay in its scene farther out.
    larp_hle::rtscene::install(image.base());
    // C3NORT shadow77: and its last sun cascade by its own extension (LARP_LAST_CASCADE).
    larp_hle::lastcascade::install(image.base());
    // C3RAW: what the title is told for raw reflections under Ray Reconstruction.
    larp_hle::rrtitle::install(image.base());
    // C3FIDELITY: the black bars on request, the far corners of the near things' area (docs/topics/fidelity-ports.md).
    larp_hle::bars::install(image.base());
    larp_hle::nearcorners::install(image.base());
    // C3NORT: and the openings of its rooms, for the replacements' daylight.
    larp_hle::openings::install(image.base());
    crate::hooks::constant_uploads(&hash, image.base());
    crate::hooks::capacities(&hash, image.base());
    crate::pieces::install(&hash, image.base()).map_err(anyhow::Error::msg)?;
    crate::hooks::stream_pager(&hash, image.base(), stream_budget.map(|mb| mb << 20)).map_err(anyhow::Error::msg)?;
    crate::mips::install(&hash, image.base()).map_err(anyhow::Error::msg)?;
    crate::hooks::streamed_final(&hash, image.base());
    // C3INPUT: our input's hooks (keys, mouse, map, button prompts); larp's mouse
    // look only with VICTORY_INPUT=larp.
    if larp_hle::modules::vinput::ours() {
        larp_hle::modules::vinput::install(image.base());
    } else {
        larp_hle::mouselook::install_for(&hash, image.base());
    }
    crate::hooks::render_phases(&hash, image.base());
    crate::hooks::render_phases_create(&hash, image.base());
    crate::hooks::reflex(&hash, image.base());
    crate::sixty::install(&hash, image.base()); // C3SIXTY
    // C3DROPIT: the main thread's joins wake the job workers (the cut `join`).
    // SAFETY: the mapped title image; no title code runs yet.
    unsafe { larp_hle::joinwake::install(&hash, image.base()) };
    // C3LMB: textures for the output's size, no darker edges while aiming (docs/topics/lmb-ports.md).
    // SAFETY: as above.
    unsafe { larp_hle::lmb::install(&hash, image.base()) };
    #[cfg(feature = "dev")] // C3HUNT
    // SAFETY: as above.
    unsafe { larp_hle::lodwatch::install(&hash, image.base()) };
    // C3LIGHT: the player's headlights may take the sharp shadow maps (docs/topics/lamp-shadows.md "The player's headlights").
    // SAFETY: as above.
    unsafe { larp_hle::headlights::install(&hash, image.base()) };
    // C3LIGHT: how often the title halves the sun's drawn maps, and whole ones on request (its "The sun's drawn maps in motion").
    // SAFETY: as above.
    unsafe { larp_hle::sunmaps::install(&hash, image.base()) };
    // C3LIGHT: the screen probes' grid is the level's own.
    // SAFETY: as above.
    unsafe { larp_hle::probegrid::install(&hash, image.base()) };
    // SAFETY: as above.
    unsafe { larp_hle::keylight::install(&hash, image.base()) }; // C3PT
    crate::titlefix::install(&hash, image.base()); // C3HANG
    crate::water_glass::install(&hash, image.base()); // C3LIGHT
    crate::phone_exposure::install(&hash, image.base()); // C3LIGHT
    crate::own_size::install(&hash, image.base()); // C3LIGHT
    crate::no_model::install(&hash, image.base()); // C3LIGHT
    larp_hle::titletune::start(image.base()); // C3GAMECPU
    // C3LMB: hair in the sun's tiled shadows, the water disturbers' order (docs/topics/lmb-ports.md).
    #[cfg(not(feature = "diagnostics"))]
    {
        let kept = crate::heap::keep(larp_hle::lmb::ram());
        tracing::info!("heap: our allocations go to {}, freed pages {}", crate::heap::name(), if kept { "kept" } else { "given back" });
    }
    crate::hair::install(image.base(), image.info().size_of_image as usize);
    crate::hair::install_rays(image.base(), image.info().size_of_image as usize); // C3LIGHT
    // C3BV: more pages for the per-frame ring, the mix buffers zeroed in the caches (docs/topics/bv-ports.md).
    larp_hle::bvpatch::frame_ring(&hash, image.base());
    larp_hle::bvpatch::audio_zero(&hash, image.base());
    larp_hle::bvpatch::frame_batches(&hash, image.base()); // C3V9
    larp_hle::listcuts::install(&hash, image.base()); // C4STEPS
    larp_hle::listcuts::draw_roots(&hash, image.base());
    larp_hle::jobpools::install(&hash, image.base()); // C4STEPS
    // C3CH3: a larger pool of instance data, the sound mixed on its own thread (docs/topics/chapter3-play.md).
    larp_hle::ch3fix::install(&hash, image.base());
    // C3CRASH: a character's animation records that nobody takes no longer write over other memory.
    // SAFETY: the mapped title image; no title code runs yet.
    unsafe { larp_hle::animblock::install(&hash, image.base(), image.info().size_of_image as usize) };
    // C3TU: faults of the scripts and the weather that later updates name (docs/topics/title-update.md).
    // SAFETY: the mapped title image; no title code runs yet.
    unsafe { larp_hle::titleupdate::install(&hash, image.base(), image.info().size_of_image as usize) };
    // C3EHOOK: faults of the title's that end or stop the game (docs/topics/title-update.md "Guards"), the camera's whole turn in its
    // motion data, and where its ray-tracing item's time goes (docs/topics/enginehook-ports.md).
    // SAFETY: the mapped title image; no title code runs yet.
    unsafe {
        larp_hle::titleguards::install(&hash, image.base());
        larp_hle::fullturn::install(&hash, image.base());
        larp_hle::aliaspages::install(&hash, image.base()); // C3HUNT
        larp_hle::psobytes::install(&hash, image.base()); // C3HUNT
        larp_hle::rtwalk::install(&hash, image.base());
    }
    // C3MENU3: our menu and the exit in the title's pause menu (docs/topics/ui.md "The pause menu's two entries").
    larp_hle::pausemenu::install(&hash, image.base());
    // SAFETY: the mapped title image; no title code runs yet.
    unsafe { larp_hle::water_order::install(&hash, image.base(), image.info().size_of_image as usize) };
    // C3MENU3: the add-ons, after every hook of our own (docs/topics/addons.md).
    // SAFETY: the title's mapped image, none of whose code runs yet.
    unsafe { crate::addons::install(&hash, image.base(), image.info().size_of_image as usize, &cfg, exe) };
    crate::hooks::global_tables(&hash, image.base());
    crate::hooks::descriptor_tables(&hash, image.base());
    crate::hooks::wcheap_final(&hash, image.base());
    dlss(&hash, &image)?;
    crate::hooks::view_pool_free(&hash, image.base());
    crate::hooks::view_heap_split(&hash, image.base()); // C3ERRORS
    crate::hooks::stream_band_choice(&hash, image.base());
    crate::hooks::settings(&hash, image.base());
    crate::hooks::rain_height_range(&hash, image.base());
    crate::copyback::install(&hash, image.base()).map_err(anyhow::Error::msg)?;
    #[cfg(feature = "diagnostics")]
    crate::hooks::mip_counts(&hash, image.base());
    #[cfg(feature = "diagnostics")]
    crate::hooks::speech(&hash, image.base());
    crate::hooks::video_planes(&hash, image.base());
    crate::heap_events::heap_events(&hash, image.base());
    let late = LateDlls {
        host: resolver.host.clone(),
        title_dir: title_dir.to_owned(),
        cache_dir: images,
        policy,
        mapped: std::sync::Mutex::new(dlls.clone()),
        lock: LoaderLock::default(),
    };
    larp_hle::runtime::set_title_dll_loader(Box::new(move |file| {
        late.load(file, show).map_err(|e| format!("{e:#}"))
    }));
    // SAFETY: imports are bound; from here on we run title code.
    let main = unsafe { Arc::new(image).spawn_main(dlls, larp_hle::modules::placement::title_thread)? };
    let result = main.join();
    larp_hle::drain_reset_drops(); // C3HUNT
    let code = result.map_err(|_| anyhow::anyhow!("title main thread panicked"))??;
    println!("title exited with {code}");
    Ok(())
}

/// The title's calls into the console's ray-tracing structure builder
/// (`XboxBvhBuilder.dll`) go to `larp_gpu::bvh`, which answers the prebuild with the host's
/// sizes and the build, rehydrate and copy calls with host structures alone (the prebuild with
/// the DLL's own when the host has no ray tracing), and the title's structure memory is the
/// layer's buffers (`crate::hooks::bvh_memory`). Only if all four imports are there and both
/// memory functions are detoured; else no import is touched (a detour placed runs the function
/// as it was), and nothing builds the title's structures.
fn bvh_builder(image: &larp_loader::LoadedImage, hash: &str) -> Result<()> {
    use larp_hle::bvh;
    const DLL: &str = "xboxbvhbuilder";
    const PREBUILD: &str = "?GetRaytracingAccelerationStructurePrebuildInfo@XboxBvhBuilder@@";
    let imports = [
        (PREBUILD, bvh::prebuild as *const () as usize),
        ("?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@", bvh::build as *const () as usize),
        ("?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@", bvh::rehydrate as *const () as usize),
        ("?CopyRaytracingAccelerationStructure@XboxBvhBuilder@@", bvh::copy as *const () as usize),
    ];
    // All four first: one missing, or bound to nothing (the prebuild's is called without host
    // ray tracing), leaves every slot as it was.
    let bound = |symbol: &str| image.bound_import(DLL, symbol).is_some_and(|(_, at)| at != 0);
    if let Some((missing, _)) = imports.iter().find(|(symbol, _)| !bound(symbol)) {
        tracing::warn!("hook: none for the ray-tracing structure builder: no bound import {missing}");
        return Ok(());
    }
    if !crate::hooks::bvh_memory(hash, image.base()) {
        tracing::warn!("hook: none for the ray-tracing structure builder: its structure memory's functions are not detoured");
        return Ok(());
    }
    let mut console_prebuild = 0;
    for (symbol, entry) in imports {
        let original = image.hook_import(DLL, symbol, entry)?;
        if symbol == PREBUILD {
            console_prebuild = original.unwrap_or(0);
        }
        tracing::debug!("hook: {symbol} (host ray tracing)");
    }
    bvh::now_hooked(console_prebuild);
    Ok(())
}

/// Unless `LARP_UPSCALER=off`: the title's FidelityFX upscaler is answered
/// by DLSS or FSR (`larp_gpu::dlss`, `larp_gpu::fsr`): the four
/// FidelityFX imports go to the layer and the title's upscaler pick is
/// detoured to the FidelityFX path. Everything is checked first (the build's
/// hooks, the imports, NGX and AMD's runtime on the host device); each of
/// the two missing is said, and with neither the title is left as it is.
fn dlss(hash: &str, image: &larp_loader::LoadedImage) -> Result<()> {
    use larp_hle::dlss;
    if !dlss::wanted() {
        return Ok(());
    }
    let not_used = |why: &str| {
        println!("dlss           not used: {why}");
        dlss::not_used(why);
    };
    const DLL: &str = "amd_fidelityfx_loader_xbox";
    let Some(mode) = larp_game::hooks::hooks(hash).and_then(|h| h.upscaler_mode) else {
        not_used("no hooks for this build (the upscaler's pick)");
        return Ok(());
    };
    let imports = [
        ("ffxCreateContext", dlss::create_context as *const () as usize),
        ("ffxDestroyContext", dlss::destroy_context as *const () as usize),
        ("ffxDispatch", dlss::dispatch as *const () as usize),
        ("ffxQuery", dlss::query as *const () as usize),
    ];
    if let Some((missing, _)) = imports.iter().find(|(symbol, _)| image.bound_import(DLL, symbol).is_none()) {
        not_used(&format!("no import {missing}"));
        return Ok(());
    }
    // Each upscaler readied by itself: one missing leaves the other.
    let mut ready = false;
    for (upscaler, name, prepared) in [(dlss::DLSS, "DLSS", dlss::prepare()), (dlss::FSR, "FSR", larp_hle::fsr::prepare())] {
        match prepared {
            Ok(line) => {
                println!("dlss           {name}: {line}");
                ready = true;
            }
            Err(why) => {
                println!("dlss           {name} not there: {why}");
                dlss::missing(upscaler, &why);
            }
        }
    }
    if !ready {
        not_used("neither DLSS nor FSR is there");
        return Ok(());
    }
    // The imports first: only the FidelityFX path calls them, and it is not
    // taken until the pick is detoured. The console's FidelityFX code is
    // never called.
    for (symbol, entry) in imports {
        image.hook_import(DLL, symbol, entry)?;
        tracing::debug!("hook: {symbol} (LARP_UPSCALER)");
    }
    if crate::hooks::upscaler_mode(image.base(), &mode) {
        // Frame generation goes by the upscaler dispatch's inputs.
        crate::hooks::camera_source(hash, image.base());
        // Each generator's answer: DLSS's where Streamline is set up,
        // AMD's where its runtime loads (`larp_hle::ffx::prepare`).
        for line in larp_hle::dlssfg::prepare() {
            println!("dlss           {line}");
        }
    }
    Ok(())
}

/// The debugging aids (README): scheduled stack dumps.
#[cfg(feature = "diagnostics")]
fn diagnostics() {
    larp_loader::dump_stacks_on_schedule();
    larp_hle::modules::audio::timing_probe();
}

/// DLLs the host or our runtime provide are never taken from the title.
fn title_dll(host: &larp_hle::HostPolicy, dll: &str) -> bool {
    !host.allows(dll) && !larp_hle::registry().iter().any(|m| m.serves(dll))
}

/// Title DLLs the title loads itself (`LoadLibrary`) that nothing imports,
/// e.g. The title's upscaler behind its FidelityFX loader.
struct LateDlls {
    host: larp_hle::HostPolicy,
    title_dir: std::path::PathBuf,
    cache_dir: std::path::PathBuf,
    policy: larp_loader::UnimplementedPolicy,
    /// Every title DLL mapped so far, to bind new ones against.
    mapped: std::sync::Mutex<Vec<(String, larp_loader::LoadedImage)>>,
    lock: LoaderLock,
}

impl LateDlls {
    /// Every `LoadLibrary` of the title comes here first. Returns a title
    /// image called `file`, mapping it and the title DLLs it needs first,
    /// binding them and running their `DllMain` on the calling thread, as
    /// the Windows loader would; `None` if `file` is no title image.
    fn load(
        &self,
        file: &str,
        show: impl Fn(&str, larp_loader::BindReport),
    ) -> Result<Option<usize>> {
        use larp_hle::runtime::{forget_image, image_named, set_image_path};
        // Waits while another thread initialises a DLL; a `DllMain` that
        // loads another DLL re-enters.
        self.lock.hold(|| {
            if let Some(base) = image_named(file) {
                return Ok(Some(base));
            }
            let new = {
                let mut mapped = self.mapped.lock().unwrap_or_else(|e| e.into_inner());
                let wanted = |dll: &str| title_dll(&self.host, dll) && image_named(dll).is_none();
                let new = larp_loader::load_title_dll(
                    file,
                    &self.title_dir,
                    &self.cache_dir,
                    &wanted,
                )?;
                let hle = larp_hle::HleResolver::new(self.host.clone());
                let old = larp_loader::WithTitleDlls {
                    inner: &hle,
                    dlls: &mapped,
                };
                let resolver = larp_loader::WithTitleDlls {
                    inner: &old,
                    dlls: &new,
                };
                for (name, dll) in &new {
                    println!(
                        "title dll      {name} at {:#x} (loaded by the title)",
                        dll.base()
                    );
                    show(name, dll.bind_imports(&resolver, self.policy)?);
                    set_image_path(dll.base(), &self.title_dir.join(name));
                }
                // Visible before their `DllMain`s run, which may load more.
                mapped.extend(new.iter().cloned());
                new
            };
            let failed = new.iter().enumerate().find_map(|(i, (name, dll))| {
                // SAFETY: bound above, dependencies attached first.
                let attached = unsafe { dll.attach() };
                attached
                    .err()
                    .map(|e| (i, e.context(format!("attaching {name}"))))
            });
            let Some((i, error)) = failed else {
                return Ok(new.last().map(|(_, dll)| dll.base()));
            };
            // As `LoadLibrary` does when a `DllMain` fails: detach what this
            // load attached (the failed one too) and unmap all of it.
            let bases: Vec<_> = new.iter().map(|(_, d)| d.base()).collect();
            self.mapped
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|(_, d)| !bases.contains(&d.base()));
            for (_, done) in new[..=i].iter().rev() {
                // SAFETY: attached (or failing to) on this thread just now.
                unsafe { done.detach() };
            }
            for (_, dll) in new {
                forget_image(dll.base());
                // SAFETY: detached, and no title code holds it yet.
                unsafe { dll.unload() };
            }
            Err(error)
        })
    }
}

/// The Windows loader lock's shape: one thread at a time, re-entered by
/// the thread that holds it.
#[derive(Default)]
struct LoaderLock {
    owner: std::sync::Mutex<(Option<std::thread::ThreadId>, usize)>,
    free: std::sync::Condvar,
}

impl LoaderLock {
    fn hold<T>(&self, f: impl FnOnce() -> T) -> T {
        let me = std::thread::current().id();
        let lock = || self.owner.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut owner = lock();
            while owner.0.is_some_and(|o| o != me) {
                owner = self.free.wait(owner).unwrap_or_else(|e| e.into_inner());
            }
            *owner = (Some(me), owner.1 + 1);
        }
        let result = f();
        let mut owner = lock();
        owner.1 -= 1;
        if owner.1 == 0 {
            owner.0 = None;
            self.free.notify_one();
        }
        result
    }
}

/// C3NORT: what `larp rt-tier` prints before the tier.
pub(crate) const TIER_LINE: &str = "rt-tier ";

/// C3NORT: the card's ray-tracing tier in tenths, asked of `larp rt-tier` in a process of its
/// own (`larp_hle::nort::probe_tier` says why); `None` if it gave none in 20 s.
fn card_tier() -> Option<u32> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let started = std::time::Instant::now();
    let exe = std::env::current_exe().ok()?;
    let mut child = match Command::new(exe)
        .arg("rt-tier")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            tracing::warn!("ray tracing: the card's tier not read ({e}): the setting is left as it is");
            return None;
        }
    };
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < std::time::Duration::from_secs(20) => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                tracing::warn!("ray tracing: the card's tier not read in 20 s: the setting is left as it is");
                return None;
            }
        }
    }
    let mut out = String::new();
    use std::io::Read;
    let _ = child.stdout.take()?.read_to_string(&mut out);
    let tier = parse_tier(&out);
    tracing::info!(
        tier = tier.map(larp_hle::nort::tier_name).as_deref().unwrap_or("not read"),
        ms = started.elapsed().as_millis() as u64,
        "ray tracing: the card's DirectX ray-tracing tier (larp rt-tier)"
    );
    if tier.is_none() {
        tracing::warn!("ray tracing: larp rt-tier gave no tier: the setting is left as it is");
    }
    tier
}

/// The tier in `larp rt-tier`'s output.
fn parse_tier(out: &str) -> Option<u32> {
    out.lines().find_map(|l| l.trim().strip_prefix(TIER_LINE)).and_then(|t| t.trim().parse().ok())
}

#[cfg(test)]
mod tier_tests {
    #[test]
    fn the_tier_line_is_read() {
        assert_eq!(super::parse_tier("rt-tier 11\r\n"), Some(11));
        assert_eq!(super::parse_tier("something\nrt-tier 0\n"), Some(0));
        assert_eq!(super::parse_tier(""), None);
        assert_eq!(super::parse_tier("rt-tier x"), None);
    }
}
