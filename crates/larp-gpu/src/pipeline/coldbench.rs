//! C3COLD: what a cold start's pipelines cost, over the user's own lists
//! (docs/topics/pipelines.md "Measuring"). Run by hand under the build lock:
//! `LARP_CENSUS_DIR` (a cache's `pipelines` folder, only read), then
//! `cargo test --release -p larp-gpu -- --ignored cold_bench --nocapture`.
//!
//! `LARP_COLD_LIST=<folder>`: each pipeline's own time and programs in `list.txt` there, a line
//! each, and each program's DXIL beside it. `LARP_COLD_ONLY=<stage>`: that stage alone.
//!
//! Nothing is kept on disk otherwise: no blob folder and no shader cache are set, and the
//! runtime's and the driver's implicit caches are off for the process where the
//! host allows it (`LARP_COLD_CACHES=1` leaves them on).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

use super::Shader;
use super::host::HostPipeline;

/// The runtime `larp.exe` runs on, for a copy of the test program linked with
/// `/EXPORT:D3D12SDKVersion,DATA` and `/EXPORT:D3D12SDKPath,DATA` and with `D3D12\` beside it
/// (`apps/larp/src/agility.rs`); without the exports nothing reads them.
#[unsafe(no_mangle)]
#[used]
pub static D3D12SDKVersion: u32 = 620;
#[repr(transparent)]
pub struct SdkPath(*const u8);
// SAFETY: it points to a constant.
unsafe impl Sync for SdkPath {}
#[unsafe(no_mangle)]
#[used]
pub static D3D12SDKPath: SdkPath = SdkPath(c".\\D3D12\\".as_ptr().cast());

/// This thread's processor time, ms.
fn thread_ms() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let mut t = [FILETIME::default(); 4];
    let [a, b, k, u] = &mut t;
    // SAFETY: four times of our own to write to.
    unsafe { GetThreadTimes(GetCurrentThread(), a, b, k, u) }.expect("times");
    let ms = |f: &FILETIME| ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) as f64 / 1e4;
    ms(k) + ms(u)
}

/// The process' processor time, ms.
fn process_ms() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut t = [FILETIME::default(); 4];
    let [a, b, k, u] = &mut t;
    // SAFETY: four times of our own to write to.
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u) }.expect("times");
    let ms = |f: &FILETIME| ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) as f64 / 1e4;
    ms(k) + ms(u)
}

/// Runs `job(i)` for every i below `n` on `threads` threads: wall s, the jobs'
/// wall and processor s, the process' processor s, and the longest job's s.
fn spread(n: usize, threads: usize, job: impl Fn(usize) + Sync) -> [f64; 5] {
    let next = AtomicUsize::new(0);
    let sums = [const { AtomicU64::new(0) }; 3];
    let (began, process) = (Instant::now(), process_ms());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let cpu = thread_ms();
                loop {
                    let i = next.fetch_add(1, Relaxed);
                    if i >= n {
                        break;
                    }
                    let at = Instant::now();
                    job(i);
                    let us = at.elapsed().as_micros() as u64;
                    sums[0].fetch_add(us, Relaxed);
                    sums[2].fetch_max(us, Relaxed);
                }
                sums[1].fetch_add(((thread_ms() - cpu) * 1e3) as u64, Relaxed);
            });
        }
    });
    let s = |i: usize| sums[i].load(Relaxed) as f64 / 1e6;
    [began.elapsed().as_secs_f64(), s(0), s(1), (process_ms() - process) / 1e3, s(2)]
}

/// The implicit caches of compiled code as `mode` has them from here on: `all`; `off`, none; `nodriver`, all but the
/// driver's own file; `nod3d`, all but the runtime's for the driver; `later`, all, the driver's disk flushes put off.
fn mode(mode: &str) {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface;
    let (d3d, conversions, driver) = (
        D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_D3D_CACHE_FOR_DRIVER,
        D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_D3D_CONVERSIONS,
        D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_DRIVER_MANAGED,
    );
    let off = match mode {
        "off" => Some(d3d | conversions | driver),
        "nodriver" => Some(driver),
        "nod3d" => Some(d3d),
        "all" | "later" => None,
        _ => panic!("no such mode: {mode}"),
    };
    let device = crate::host::host().expect("a card").device.cast::<ID3D12Device9>().expect("a device of today");
    super::driverstore::begin();
    super::driverstore::LATER.store(mode == "later", Relaxed);
    // SAFETY: plain calls on our device.
    let set = unsafe {
        let on = device.ShaderCacheControl(d3d | conversions | driver, D3D12_SHADER_CACHE_CONTROL_FLAG_ENABLE);
        (on, off.map(|kinds| device.ShaderCacheControl(kinds, D3D12_SHADER_CACHE_CONTROL_FLAG_DISABLE)))
    };
    println!("  caches {mode}: {set:?}, the driver's flush ours {}", super::driverstore::begun());
}

/// The runtime's and the driver's implicit caches, off unless `on`; a [`mode`] by name in `LARP_COLD_CACHES`.
fn caches(on: bool) {
    if let Ok(named) = std::env::var("LARP_COLD_CACHES")
        && named != "1"
    {
        return mode(&named);
    }
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface;
    let host = crate::host::host().expect("a card");
    if on {
        println!("implicit caches as they are");
        return;
    }
    let off = host.device.cast::<ID3D12Device9>().and_then(|d| {
        // SAFETY: a plain call on our device.
        unsafe {
            d.ShaderCacheControl(
                D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_D3D_CACHE_FOR_DRIVER
                    | D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_D3D_CONVERSIONS
                    | D3D12_SHADER_CACHE_KIND_FLAG_IMPLICIT_DRIVER_MANAGED,
                D3D12_SHADER_CACHE_CONTROL_FLAG_DISABLE,
            )
        }
    });
    println!("implicit caches off: {off:?}");
}

/// Give it a copy of a cache, never one that is in use: it writes there what it finds refused, and
/// on the system's runtime (without `LARP_TEST_SDK`) that is what larp.exe then refuses (run
/// c3benchhud1: 1,200 refused blobs, 2 min 36 s at the menu for 19 s).
///
/// What a warm start's pipelines cost, from the blobs of `LARP_WARM_CACHE` (a cache folder of
/// the benchmark's, written to when a blob is missing): the pipelines only looked up on disk, and
/// those created from their blobs, by kind.
#[test]
#[ignore = "reads a whole cache folder; run by hand"]
fn warm_bench() {
    let Some(cache) = std::env::var_os("LARP_WARM_CACHE") else { return };
    let cache = std::path::PathBuf::from(cache);
    let number = |name: &str, or: usize| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let threads = number("LARP_WARM_THREADS", 12);
    super::blobs::use_pipeline_cache(cache.join("pipelines"));
    crate::shader_cache::use_shader_cache(cache.join("shaders"));
    crate::shader_replace::open().expect("the replacements' folder");
    caches(std::env::var_os("LARP_COLD_CACHES").is_some());
    let began = Instant::now();
    let list = super::created::list();
    let containers = super::created::containers();
    println!("lists read: {} creations, {} containers, {:.2} s", list.len(), containers.len(), began.elapsed().as_secs_f64());
    let drawn = super::created::drawn();
    let began = Instant::now();
    let keyed: Vec<String> = list.iter().map(super::created::Listed::key).collect();
    println!("keys: {:.2} s on one thread", began.elapsed().as_secs_f64());
    let sample = |pick: &dyn Fn(usize) -> bool, most: usize| -> Vec<usize> {
        let all: Vec<usize> = (0..list.len()).filter(|&i| pick(i)).collect();
        let step = (all.len() / most.max(1)).max(1);
        all.into_iter().step_by(step).take(most).collect()
    };
    let has = |i: usize, stage: &str| list[i].shaders.iter().any(|(s, _)| *s == stage);
    let shaders_of = |i: usize| -> Option<Vec<Arc<Shader>>> {
        list[i].shaders.iter().map(|(s, h)| containers.get(h).map(|c| super::shader(s, c))).collect()
    };
    let most = number("LARP_WARM_EACH", 400);
    for (name, picked, warming) in [
        ("compute, created", sample(&|i| has(i, "compute"), most), false),
        ("drawn vertex, created", sample(&|i| has(i, "vertex") && drawn.contains(&keyed[i]), most), false),
        ("drawn mesh, created", sample(&|i| has(i, "mesh") && drawn.contains(&keyed[i]), most), false),
        ("graphics, looked up", sample(&|i| !has(i, "compute") && !drawn.contains(&keyed[i]), 5 * most), true),
    ] {
        let mut distinct: HashMap<String, Arc<Shader>> = HashMap::new();
        for s in picked.iter().filter_map(|&i| shaders_of(i)).flatten() {
            distinct.insert(s.hash.clone(), s);
        }
        let distinct: Vec<_> = distinct.into_values().collect();
        let t = spread(distinct.len(), threads, |i| {
            distinct[i].translated();
        });
        let count = |a: &AtomicU64| a.load(Relaxed);
        let before = [count(&super::blobs::LOADED), count(&super::blobs::MADE), count(&super::blobs::PASSED_OVER)];
        let kept = std::sync::Mutex::new(Vec::new());
        let p = spread(picked.len(), threads, |i| {
            let Some(shaders) = shaders_of(picked[i]) else { return };
            let g = list[picked[i]].graphics();
            let (made, _) = super::blobs::unless_on_disk(warming, || HostPipeline::new(&shaders, g.as_deref(), false));
            kept.lock().unwrap().push(made);
        });
        let now = [count(&super::blobs::LOADED), count(&super::blobs::MADE), count(&super::blobs::PASSED_OVER)];
        println!(
            "{name}: {} programs' translations {:.2} s wall ({:.2} ms each on its thread) | {} pipelines: {:.2} s wall, {:.2} ms              each on its thread (cpu {:.2}), longest {:.0} ms, process cpu {:.1} s; from blobs {}, made {}, passed over {}",
            distinct.len(), t[0], t[1] * 1e3 / distinct.len().max(1) as f64,
            picked.len(), p[0], p[1] * 1e3 / picked.len().max(1) as f64, p[2] * 1e3 / picked.len().max(1) as f64, p[4] * 1e3, p[3],
            now[0] - before[0], now[1] - before[1], now[2] - before[2],
        );
    }
    super::blobs::end();
}

#[test]
#[ignore = "reads the user's pipeline lists; minutes of the whole processor"]
fn cold_bench() {
    let Some(dir) = std::env::var_os("LARP_CENSUS_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    let number = |name: &str, or: usize| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    crate::shader_replace::open().expect("the replacements' folder");
    let list = super::created::list_of(&dir);
    let containers = super::created::containers_of(&dir);
    caches(std::env::var_os("LARP_COLD_CACHES").is_some());
    let threads: Vec<usize> = std::env::var("LARP_COLD_THREADS")
        .unwrap_or_else(|_| "12,16,8,12".into())
        .split(',')
        .filter_map(|v| v.parse().ok())
        .collect();
    // Kinds: compute, the menu batch's graphics, mesh. Each round takes other pipelines, the
    // last round the first one's again (the same time again: no cache helped).
    let kind = |l: &super::created::Listed| {
        if l.shaders.iter().any(|(s, _)| *s == "compute") {
            0
        } else if l.shaders.iter().any(|(s, _)| *s == "mesh") {
            2
        } else {
            1
        }
    };
    let mut by: [Vec<&super::created::Listed>; 3] = Default::default();
    for l in &list {
        by[kind(l)].push(l);
    }
    let sizes = [number("LARP_COLD_COMPUTE", 96), number("LARP_COLD_GRAPHICS", 1000), number("LARP_COLD_MESH", 400)];
    for (k, name) in ["compute", "graphics", "mesh"].iter().enumerate() {
        println!("{name}: {} listed, {} a round", by[k].len(), sizes[k]);
        if sizes[k] == 0 {
            continue;
        }
        let rounds = threads.len();
        let step = (by[k].len() / (sizes[k] * rounds)).max(1);
        for (round, &threads) in threads.iter().enumerate() {
            // (`LARP_COLD_MODES`: a [`mode`] a round.)
            if let Some(modes) = std::env::var("LARP_COLD_MODES").ok().filter(|m| !m.is_empty()) {
                let modes: Vec<&str> = modes.split(',').collect();
                mode(modes[round % modes.len()]);
            }
            let flushes = super::driverstore::counts();
            // The last round is the first again, its shaders made anew.
            let from = if round + 1 == rounds && rounds > 1 { 0 } else { round };
            let picked: Vec<_> = by[k].iter().skip(from * step / rounds).step_by(step).take(sizes[k]).collect();
            let mut shaders: HashMap<&str, Arc<Shader>> = HashMap::new();
            for l in &picked {
                for (stage, hash) in &l.shaders {
                    if let Some(c) = containers.get(hash) {
                        shaders.entry(hash).or_insert_with(|| super::fresh_shader(stage, c));
                    }
                }
            }
            let distinct: Vec<Arc<Shader>> = shaders.values().cloned().collect();
            let t = spread(distinct.len(), threads, |i| {
                distinct[i].translated();
            });
            let failed = AtomicUsize::new(0);
            let slow = std::sync::Mutex::new(Vec::<(u64, String)>::new());
            let only = std::env::var("LARP_COLD_ONLY").ok();
            let wanted = |stage: &str| only.as_deref().is_none_or(|o| stage == o);
            let p = spread(picked.len(), threads, |i| {
                let l = picked[i];
                let made: Option<Vec<_>> =
                    l.shaders.iter().filter(|(s, _)| wanted(s)).map(|(_, h)| shaders.get(h.as_str()).cloned()).collect();
                let at = Instant::now();
                let pso = made.and_then(|s| HostPipeline::new(&s, l.graphics().as_deref(), false));
                if pso.is_none() {
                    failed.fetch_add(1, Relaxed);
                }
                let programs: Vec<_> = l.shaders.iter().filter(|(s, _)| wanted(s)).map(|(s, h)| format!("{s} {h}")).collect();
                slow.lock().unwrap().push((at.elapsed().as_millis() as u64, programs.join(" ")));
            });
            let mut slow = slow.into_inner().unwrap();
            slow.sort_unstable_by(|a, b| b.cmp(a));
            if let Some(folder) = std::env::var_os("LARP_COLD_LIST").map(std::path::PathBuf::from) {
                use std::io::Write;
                let lines: String = slow.iter().map(|(ms, programs)| format!("{name} {ms} {programs}\n")).collect();
                let list = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("list.txt"));
                list.and_then(|mut f| f.write_all(lines.as_bytes())).expect("the list");
                for (hash, s) in &shaders {
                    if let Some(t) = s.translated().filter(|_| wanted(s.stage)) {
                        std::fs::write(folder.join(format!("{hash}.dxil")), &t.host.dxil).expect("a program");
                    }
                }
            }
            let q = |f: f64| slow[((slow.len() - 1) as f64 * f) as usize].0;
            println!(
                "  {threads:2} threads, sample {from}: translate {} programs: {:.1} s wall, {:.1} of the threads ({:.1} cpu), \
                 process cpu {:.1}, longest {:.1} | create {} ({} not made): {:.1} s wall ({:.1} a s), {:.1} of the threads \
                 ({:.1} cpu), process cpu {:.1}, longest {:.1}; ms median {} p90 {} p99 {}",
                distinct.len(), t[0], t[1], t[2], t[3], t[4],
                picked.len(), failed.load(Relaxed), p[0], picked.len() as f64 / p[0], p[1], p[2], p[3], p[4],
                q(0.5), q(0.1), q(0.01),
            );
            let now = super::driverstore::counts();
            let [put_off, made, made_ms, ours, ours_ms, _]: [u64; 6] = std::array::from_fn(|i| now[i] - flushes[i]);
            println!("     the driver's flushes: {put_off} put off, {made} made in {made_ms} ms; {ours} of ours in {ours_ms} ms");
        }
    }
    // Twins: pipelines of the same programs, whose state alone differs, and quad mask variants,
    // made right after their first: what the driver takes again for them.
    let mut groups: HashMap<String, Vec<&super::created::Listed>> = HashMap::new();
    for l in by[1].iter().chain(&by[2]) {
        groups.entry(format!("{:?}", l.shaders)).or_default().push(l);
    }
    let mut pairs: Vec<_> = groups.into_values().filter(|g| g.len() > 1).map(|g| (g[0], g[g.len() - 1])).collect();
    pairs.sort_by_key(|(a, _)| a.key());
    let step = (pairs.len() / number("LARP_COLD_TWINS", 300).max(1)).max(1);
    let pairs: Vec<_> = pairs.into_iter().step_by(step).collect();
    let us = [const { AtomicU64::new(0) }; 4];
    spread(pairs.len(), 12, |i| {
        let (a, b) = pairs[i];
        let shaders: Option<Vec<_>> = a.shaders.iter().map(|(s, h)| containers.get(h).map(|c| super::fresh_shader(s, c))).collect();
        let Some(shaders) = shaders else { return };
        for s in &shaders {
            s.translated();
            if s.stage == "pixel" {
                s.quad_translated();
            }
        }
        for (n, (l, quad)) in [(a, false), (b, false), (a, true)].into_iter().enumerate() {
            let at = Instant::now();
            drop(HostPipeline::new(&shaders, l.graphics().as_deref(), quad));
            us[n].fetch_add(at.elapsed().as_micros() as u64, Relaxed);
        }
        us[3].fetch_add(1, Relaxed);
    });
    let n = us[3].load(Relaxed).max(1) as f64;
    let ms = |i: usize| us[i].load(Relaxed) as f64 / 1e3 / n;
    println!("twins: {n} pairs on 12 threads: first {:.1} ms, same programs other state {:.1} ms, quad mask variant {:.1} ms", ms(0), ms(1), ms(2));
}

/// C3LMB: the programs of the three lists taken from larp-more-better (`emit/by_hash.rs` `CUBE_ARRAYS`,
/// `ROUNDED_POINT_SAMPLES`, `BOUNDED_SCALAR_READS`), the title's own code: each rule changes its programs, and every
/// pipeline of the user's list with one of them is made on the card. Run alone (it sets the rules' switches).
#[test]
#[ignore = "reads the user's pipeline lists"]
fn ported_lists_make_their_pipelines() {
    let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
    crate::shader_replace::open().expect("the replacements' folder");
    let list = super::created::list_of(&dir);
    let containers = super::created::containers_of(&dir);
    caches(false);
    let wanted = [
        ("LARP_CUBE_ARRAYS", "55e52a40b5d79b20"),
        ("LARP_CUBE_ARRAYS", "a885ba5d98ce46bf"),
        ("LARP_CUBE_ARRAYS", "5d4389902b7a1230"),
        ("LARP_CUBE_ARRAYS", "84d690628d0f4d29"),
        ("LARP_CUBE_ARRAYS", "3418d12baef02f3c"),
        ("LARP_CUBE_ARRAYS", "9ef4880c6edb2123"),
        ("LARP_ROUNDED_POINTS", "52a86f2c41d1882b"),
        ("LARP_BOUNDED_SCALAR_READS", "fd67a8f1ed9dbd52"),
        ("LARP_BOUNDED_SCALAR_READS", "99c77b686a2d332c"),
    ];
    let (mut faults, mut made) = (Vec::new(), 0);
    for (switch, hash) in wanted {
        let Some(c) = containers.get(hash) else {
            faults.push(format!("{hash}: not in the list"));
            continue;
        };
        let Some((stage, _)) = list.iter().flat_map(|l| &l.shaders).find(|(_, h)| h == hash) else {
            faults.push(format!("{hash}: in no pipeline"));
            continue;
        };
        let code = |on: bool| {
            // SAFETY: this test runs alone.
            unsafe { std::env::set_var(switch, if on { "1" } else { "0" }) };
            super::fresh_shader(stage, c).translated().map(|t| (t.host.dxil.clone(), t.replaced, format!("{:?}", t.host.slot_views)))
        };
        let (off, on) = (code(false), code(true));
        match (&off, &on) {
            (Some(a), Some(b)) if b.1 => println!("{hash} {stage}: a replacement stands in ({} bytes, {})", b.0.len(), a.0 == b.0),
            (Some(a), Some(b)) if a.0 == b.0 && a.2 == b.2 => faults.push(format!("{hash}: {switch} changes nothing")),
            (Some(a), Some(b)) => println!(
                "{hash} {stage}: {} bytes without the rule, {} with it; views alone in a slot {} then {}",
                a.0.len(), b.0.len(), a.2, b.2
            ),
            _ => faults.push(format!("{hash}: does not translate (off {}, on {})", off.is_some(), on.is_some())),
        }
        let (mut n, mut failed) = (0, 0);
        for l in list.iter().filter(|l| l.shaders.iter().any(|(_, h)| h == hash)).take(8) {
            let shaders: Option<Vec<_>> =
                l.shaders.iter().map(|(s, h)| containers.get(h).map(|c| super::fresh_shader(s, c))).collect();
            let Some(shaders) = shaders else { continue };
            n += 1;
            failed += usize::from(HostPipeline::new(&shaders, l.graphics().as_deref(), false).is_none());
        }
        println!("  {n} pipelines, {failed} not made");
        made += n - failed;
        if failed > 0 || n == 0 {
            faults.push(format!("{hash}: {failed} of {n} pipelines not made"));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
    assert!(made >= wanted.len());
}

/// C3LOOSE (docs/topics/fidelity-ports.md "Color exports"), over the title's own pixel programs: one that declares its
/// targets with a gap (0, 2, 4) left its last target unwritten with the exports taken by number, and writes every one
/// of them with the exports taken in order; its pipelines are made on the card. A program without a gap translates to
/// the same code either way (every 80th of them is compared). Run alone (it sets the rule's switch).
#[test]
#[ignore = "reads the user's pipeline lists"]
fn color_exports_reach_every_declared_target() {
    let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
    crate::shader_replace::open().expect("the replacements' folder");
    let list = super::created::list_of(&dir);
    let containers = super::created::containers_of(&dir);
    caches(false);
    // Each declared target: its number, the channels declared, those of them the program says it never writes.
    let targets = |container: &[u8]| -> Vec<(u32, u8, u8)> {
        let c = larp_shader::Container::parse(container).expect("a container");
        let Some(part) = c.part(larp_shader::FourCC::OSG1) else { return Vec::new() };
        let word = |at: usize| u32::from_le_bytes(part.data[at..at + 4].try_into().expect("a word"));
        let mut out: Vec<_> = (0..word(0) as usize)
            .map(|i| word(4) as usize + 32 * i)
            .filter(|&at| word(at + 12) == 64)
            .map(|at| (word(at + 20), part.data[at + 24], part.data[at + 24] & part.data[at + 25]))
            .collect();
        out.sort_unstable();
        out
    };
    let pixels: std::collections::BTreeSet<&str> = list
        .iter()
        .flat_map(|l| &l.shaders)
        .filter(|(stage, hash)| *stage == "pixel" && containers.contains_key(hash))
        .map(|(_, hash)| hash.as_str())
        .collect();
    let (gapped, whole): (Vec<&str>, Vec<&str>) = pixels
        .iter()
        .partition(|&&h| targets(&containers[h]).iter().zip(0u32..).any(|(target, n)| target.0 != n));
    let code = |in_order: bool, hash: &str| {
        // SAFETY: this test runs alone.
        unsafe { std::env::set_var("LARP_TARGET_ORDER", if in_order { "1" } else { "0" }) };
        super::fresh_shader("pixel", &containers[hash]).translated().map(|t| t.host.dxil.clone())
    };
    let unwritten = |dxil: &[u8]| targets(dxil).iter().filter(|t| t.1 != 0 && t.1 == t.2).map(|t| t.0).collect::<Vec<_>>();
    let (mut faults, mut by_number, mut made) = (Vec::new(), 0, 0);
    for &hash in &gapped {
        let (Some(before), Some(now)) = (code(false, hash), code(true, hash)) else {
            faults.push(format!("{hash}: does not translate"));
            continue;
        };
        by_number += usize::from(!unwritten(&before).is_empty());
        if !unwritten(&now).is_empty() {
            faults.push(format!("{hash}: targets {:?} never written", unwritten(&now)));
        }
        for l in list.iter().filter(|l| l.shaders.iter().any(|(_, h)| h == hash)).take(2) {
            let shaders: Option<Vec<_>> =
                l.shaders.iter().map(|(s, h)| containers.get(h).map(|c| super::fresh_shader(s, c))).collect();
            let Some(shaders) = shaders else { continue };
            match HostPipeline::new(&shaders, l.graphics().as_deref(), false) {
                Some(_) => made += 1,
                None => faults.push(format!("{hash}: a pipeline not made")),
            }
        }
    }
    let same = whole.iter().step_by(80).filter(|h| code(false, h) == code(true, h)).count();
    println!(
        "{} pixel programs, {} with a gap among their targets: {by_number} left one unwritten by number, {} in order; \
         {made} of their pipelines made; {same} of {} without a gap the same either way",
        pixels.len(),
        gapped.len(),
        faults.len(),
        whole.len().div_ceil(80),
    );
    assert!(faults.is_empty(), "{faults:#?}");
    assert!(!gapped.is_empty() && by_number == gapped.len() && made > 0);
    assert_eq!(same, whole.len().div_ceil(80));
}

/// C3CPU: every pipeline of the list with a program named in `LARP_COLD_WHY` (a file, a hash a line) is made; those
/// that are not are told with what the debug layer says of them. Run alone, with `LARP_D3D12_DEBUG=1`.
#[test]
#[ignore = "reads the user's pipeline lists"]
fn named_pipelines_are_made() {
    /// Prints the warnings (the host moves the layer's messages into the log).
    struct Say;
    impl tracing::field::Visit for Say {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            print!(" {}={value:?}", field.name());
        }
    }
    impl tracing::Subscriber for Say {
        fn enabled(&self, m: &tracing::Metadata<'_>) -> bool {
            *m.level() <= tracing::Level::WARN
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            event.record(&mut Say);
            println!();
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }
    let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
    let named = std::fs::read_to_string(std::env::var_os("LARP_COLD_WHY").expect("LARP_COLD_WHY")).expect("the names");
    let named: Vec<&str> = named.split_whitespace().collect();
    tracing::subscriber::set_global_default(Say).expect("the only one");
    crate::shader_replace::open().expect("the replacements' folder");
    let (list, containers) = (super::created::list_of(&dir), super::created::containers_of(&dir));
    let picked: Vec<_> = list
        .iter()
        .filter(|l| l.shaders.iter().any(|(_, h)| named.iter().any(|n| h.starts_with(n))))
        .collect();
    let shaders: std::sync::Mutex<HashMap<String, Arc<Shader>>> = Default::default();
    let failed = std::sync::Mutex::new(Vec::new());
    let took = spread(picked.len(), 4, |i| {
        let l = picked[i];
        let of: Option<Vec<_>> = l
            .shaders
            .iter()
            .map(|(s, h)| {
                let mut shaders = shaders.lock().unwrap();
                let c = containers.get(h)?;
                Some(shaders.entry(h.clone()).or_insert_with(|| super::fresh_shader(s, c)).clone())
            })
            .collect();
        if of.and_then(|of| HostPipeline::new(&of, l.graphics().as_deref(), false)).is_none() {
            failed.lock().unwrap().push(format!("{:?} {}", l.shaders, l.graphics().map_or_else(String::new, |g| g.describe())));
        }
    });
    let failed = failed.into_inner().unwrap();
    println!("result: {} pipelines, {} not made, {:.1} s", picked.len(), failed.len(), took[0]);
    failed.iter().take(12).for_each(|f| println!("not made: {}", &f[..f.len().min(600)]));
    assert!(!picked.is_empty() && failed.is_empty());
}

/// C3OPEN (docs/topics/pipelines.md "One of each other set, ahead"): whether the code the driver keeps of one
/// pipeline of a set of programs serves another state of the set in a later process, as a larp started again needs
/// it. Two processes of this program, the driver's own cache on whatever `LARP_COLD_CACHES` says and no blobs of
/// ours: the first creates one state of each of 50 sets of mesh programs and releases it, the second another state
/// of those 50 and of 50 sets no process had, in turns. Prints what both halves took. The sets are others at each
/// run (the driver's cache is this program's folder's), and no two of them share a program.
#[test]
#[ignore = "reads the user's pipeline lists; about a minute on the card"]
fn another_state_in_a_later_process() {
    const PHASE: &str = "LARP_TEST_AHEAD_PHASE";
    const SAMPLE: &str = "LARP_TEST_AHEAD_SAMPLE";
    const EACH: usize = 50;
    let dir = std::path::PathBuf::from(std::env::var_os("LARP_CENSUS_DIR").expect("LARP_CENSUS_DIR"));
    let Ok(phase) = std::env::var(PHASE) else {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970");
        for phase in ["first", "second"] {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "pipeline::coldbench::another_state_in_a_later_process", "--ignored", "--nocapture"])
                .env(PHASE, phase)
                .env(SAMPLE, now.as_secs().to_string())
                .output()
                .expect("run");
            let said = String::from_utf8_lossy(&out.stdout);
            said.lines().filter(|l| l.contains("process: ")).for_each(|l| println!("{l}"));
            assert!(out.status.success(), "the {phase} process: {said}{}", String::from_utf8_lossy(&out.stderr));
        }
        return;
    };
    let sample = std::env::var(SAMPLE).expect(SAMPLE);
    crate::nvprofile::LEAVE.store(true, Relaxed);
    crate::shader_replace::open().expect("the replacements' folder");
    let list = super::created::list_of(&dir);
    let containers = super::created::containers_of(&dir);
    caches(true);
    let mut sets: HashMap<String, Vec<&super::created::Listed>> = HashMap::new();
    for l in list.iter().filter(|l| l.shaders.iter().any(|(s, _)| *s == "mesh")) {
        sets.entry(format!("{:?}", l.shaders)).or_default().push(l);
    }
    let mut sets: Vec<_> = sets.into_iter().filter(|(_, states)| states.len() > 1).collect();
    sets.sort_by_cached_key(|(set, _)| *blake3::hash(format!("{sample} {set}").as_bytes()).as_bytes());
    let mut used: std::collections::HashSet<&String> = std::collections::HashSet::new();
    let mut picked = Vec::new();
    for (_, states) in &sets {
        let programs = &states[0].shaders;
        if picked.len() < 2 * EACH && programs.iter().all(|(_, hash)| containers.contains_key(hash) && !used.contains(hash)) {
            used.extend(programs.iter().map(|(_, hash)| hash));
            picked.push((states[0], states[states.len() - 1]));
        }
    }
    assert_eq!(picked.len(), 2 * EACH, "sets with two states");
    // The creation's own ms, the translation made before; those the first process has are the even ones.
    let first = phase == "first";
    let took = std::sync::Mutex::new([Vec::new(), Vec::new()]);
    spread(picked.len(), 4, |i| {
        if first && i % 2 == 1 {
            return;
        }
        let l = if first { picked[i].0 } else { picked[i].1 };
        let shaders: Vec<_> = l.shaders.iter().map(|(s, h)| super::fresh_shader(s, &containers[h])).collect();
        shaders.iter().for_each(|s| {
            s.translated();
        });
        let graphics = l.graphics();
        let at = Instant::now();
        let made = HostPipeline::new(&shaders, graphics.as_deref(), false);
        let ms = at.elapsed().as_secs_f64() * 1e3;
        if made.is_none() {
            println!("{phase} process: not made: {:?}", l.shaders);
            return;
        }
        took.lock().unwrap()[i % 2].push(ms);
    });
    let say = |what: &str, mut ms: Vec<f64>| {
        let n = ms.len();
        assert!(n >= EACH / 2, "{what}: {n} made");
        ms.sort_by(f64::total_cmp);
        println!(
            "{phase} process: {what}: mean {:.1} ms, median {:.1}, longest {:.1}, {} of {n} over 100 ms",
            ms.iter().sum::<f64>() / n as f64,
            ms[n / 2],
            ms[n - 1],
            ms.iter().filter(|&&ms| ms >= 100.0).count()
        );
    };
    let [had, new] = took.into_inner().unwrap();
    if first {
        say("one state of 50 sets, released", had);
        // (The driver writes its cache on a thread of its own.)
        std::thread::sleep(std::time::Duration::from_secs(10));
    } else {
        say("another state of those 50", had);
        say("a state of 50 other sets", new);
    }
}
