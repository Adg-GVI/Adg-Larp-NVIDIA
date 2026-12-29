//! C3DROPIT: what a mesh pipeline's first draw costs the thread that records it (it decided that
//! dsvk/bandaid's `LARP_MESH_WARM`, a draw into a list that never runs, is not ported: the first
//! draw costs what a later one does; docs/topics/dropit-ports.md "Third: long frames while the city
//! streams in"). It draws with no render targets, heaps or root arguments: what a first draw of the
//! title's costs, direct and indirect, is `mesh_direct_*` and `mesh_indirect_*` of a run's line
//! (`crate::texcut`). Run by hand under the build lock, twice on the same `LARP_MESH_BLOBS` (a folder of
//! its own, never a cache in use):
//! the first run compiles the pipelines and writes their blobs, the second creates them from those,
//! as a start of the game does. `LARP_CENSUS_DIR` is a cache's `pipelines` folder, only read:
//! `cargo test -p larp-gpu --lib -- --ignored mesh_first_draw --nocapture`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::{ID3D12GraphicsCommandList, ID3D12GraphicsCommandList6};
use windows::core::Interface;

use super::Shader;
use super::host::HostPipeline;

thread_local! {
    /// The thread's list for [`draw_once`] and its allocator's lease.
    static LIST: RefCell<Option<(crate::allocators::Lease, ID3D12GraphicsCommandList)>> = const { RefCell::new(None) };
}

/// Records a mesh dispatch with `p` into this thread's own list, closed and never run; whether it
/// was recorded.
fn draw_once(p: &HostPipeline) -> bool {
    let Some(host) = crate::host::host() else { return false };
    LIST.with_borrow_mut(|slot| {
        let opened = match slot.take() {
            Some((lease, list)) => {
                drop(lease);
                crate::allocators::open(crate::allocators::DIRECT, &list).map(|lease| (lease, list))
            }
            None => crate::allocators::create(crate::allocators::DIRECT, &host.device),
        };
        let Ok((lease, list)) = opened else { return false };
        // SAFETY: an open list of ours that is closed below and never executed; live objects.
        let recorded = unsafe {
            list.SetGraphicsRootSignature(&p.root);
            list.SetPipelineState(&p.pso);
            let l6 = list.cast::<ID3D12GraphicsCommandList6>();
            match (p.vertices, &l6) {
                (Some(v), _) => v.one_group(&list),
                (None, Ok(l6)) => l6.DispatchMesh(1, 1, 1),
                _ => {}
            }
            l6.is_ok() & list.Close().is_ok()
        };
        lease.closed();
        *slot = Some((lease, list));
        recorded
    })
}

/// Sorted times: median, 95 %, longest, and how many over 5 ms.
fn said(mut ms: Vec<f64>) -> String {
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
    let over = ms.iter().filter(|&&t| t > 5.0).count();
    format!("median {:.3} ms, p95 {:.3}, longest {:.3}, over 5 ms {over}, all {:.0}", at(0.5), at(0.95), at(1.0), ms.iter().sum::<f64>())
}

#[test]
#[ignore = "reads the user's pipeline lists; run by hand"]
fn mesh_first_draw() {
    let (Some(census), Some(blobs)) = (std::env::var_os("LARP_CENSUS_DIR"), std::env::var_os("LARP_MESH_BLOBS")) else { return };
    let census = std::path::PathBuf::from(census);
    crate::nvprofile::LEAVE.store(true, Relaxed);
    super::blobs::use_pipeline_cache(std::path::PathBuf::from(blobs));
    crate::shader_replace::open().expect("the replacements' folder");
    let host = crate::host::host().expect("a card");
    println!("implicit caches off: {:?}", crate::host::driver_cache_off(&host.device));
    let list = super::created::list_of(&census);
    let containers = super::created::containers_of(&census);
    let mesh: Vec<_> = list.iter().filter(|l| l.shaders.iter().any(|(s, _)| *s == "mesh")).collect();
    let most = std::env::var("LARP_MESH_EACH").ok().and_then(|v| v.parse().ok()).unwrap_or(160usize);
    let picked: Vec<_> = mesh.iter().step_by((mesh.len() / most).max(1)).take(most).collect();
    let mut shaders: HashMap<&str, Arc<Shader>> = HashMap::new();
    for l in &picked {
        for (stage, hash) in &l.shaders {
            if let Some(c) = containers.get(hash) {
                shaders.entry(hash).or_insert_with(|| super::fresh_shader(stage, c));
            }
        }
    }
    let distinct: Vec<_> = shaders.values().cloned().collect();
    let threads = 8;
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| while distinct.get(next.fetch_add(1, Relaxed)).map(|s| s.translated()).is_some() {});
        }
    });
    // Made on several threads (a compile each, the first run), then drawn with one after another
    // on this thread: nothing else of ours runs meanwhile.
    let before = [super::blobs::LOADED.load(Relaxed), super::blobs::MADE.load(Relaxed)];
    let next = std::sync::atomic::AtomicUsize::new(0);
    let made = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(l) = picked.get(next.fetch_add(1, Relaxed)) {
                    let of: Option<Vec<_>> = l.shaders.iter().map(|(_, h)| shaders.get(h.as_str()).cloned()).collect();
                    let at = Instant::now();
                    let p = of.and_then(|s| HostPipeline::new(&s, l.graphics().as_deref(), false));
                    let ms = at.elapsed().as_secs_f64() * 1e3;
                    if let Some(p) = p {
                        made.lock().unwrap().push((p, ms));
                    }
                }
            });
        }
    });
    let made = made.into_inner().unwrap();
    let from = [super::blobs::LOADED.load(Relaxed) - before[0], super::blobs::MADE.load(Relaxed) - before[1]];
    println!("{} of {} mesh pipelines (of {} listed): from blobs {}, compiled {}", made.len(), picked.len(), mesh.len(), from[0], from[1]);
    if made.is_empty() {
        return;
    }
    println!("creation on {threads} threads: {}", said(made.iter().map(|m| m.1).collect()));
    let resident = crate::host::private_resident();
    let mut times = [const { Vec::new() }; 2];
    for t in &mut times {
        for (p, _) in &made {
            let at = Instant::now();
            assert!(draw_once(p));
            t.push(at.elapsed().as_secs_f64() * 1e3);
        }
    }
    let [first, second] = times;
    println!("first draw recorded:  {}", said(first));
    println!("second draw recorded: {}", said(second));
    println!("memory the first draws took: {:.1} MB", (crate::host::private_resident() as f64 - resident as f64) / 1048576.0);
    super::blobs::end();
}
