//! C3NORT (docs/topics/pipelines.md "Static samplers in a kept pipeline"): the static
//! samplers, made first and in one order at every start.
//!
//! NVIDIA's driver numbers a device's static samplers in the order their root signatures are made,
//! and a pipeline's cached blob holds the numbers of the samplers its code uses, as they were in
//! the process that compiled it. The driver takes the blob in any process, and where the order was
//! another one the code samples with whatever has that number there: the sun's shadow compare got a
//! plain linear sampler and gave the filtered depth for the shade. Threads make the title's root
//! signatures side by side, so the order is another one at every start. (The driver's own cache on
//! disk is right either way: only the blobs kept here are.)
//!
//! - [`first`] makes one root signature of every sampler known, right after the device and before
//!   any other root signature: the numbers are the same in every process.
//! - A pipeline's name on disk has the places of its samplers in that order ([`places`]), so a blob
//!   is only handed to a process whose order is the one it was compiled under. A blob from before
//!   has no such name and is not read.
//! - The samplers known are `seed/samplers.txt` (the title's and the replacement shaders', written by
//!   the ignored test `write_the_samplers`), then [`FILE`] beside the blobs, where one met in play
//!   is added at the end: places never move. A pipeline with a sampler that is new in this run has
//!   no place to name, so its blob is neither read nor kept; the next start knows it.
//!
//! vkd3d-proton has none of this (it keeps the samplers' descriptions): nothing is made first there
//! and the names are as they were.

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

/// A sampler's description without its register, as 32-bit words: filter, the three address modes,
/// LOD bias, anisotropy, comparison, border, the two LOD ends, and the stages that see it.
type Key = [u32; 11];

const SEED: &str = include_str!("seed/samplers.txt");

/// Beside the blobs: the samplers met in play that the seed lacks, a line each as in the seed.
const FILE: &str = "static-samplers.txt";

/// The most samplers made first: a device has room for 2032 static ones.
const MOST: usize = 1024;

struct Order {
    places: HashMap<Key, u32>,
    /// Kept for the run: the driver may give a released one's numbers away.
    _root: Option<ID3D12RootSignature>,
}

/// The order of this process; unset until [`first`].
static ORDER: OnceLock<Order> = OnceLock::new();
/// Samplers met in this run that [`ORDER`] lacks.
static LATER: Mutex<Option<HashSet<Key>>> = Mutex::new(None);
/// The places in the order this run met them: what the driver would have numbered them by, another
/// one at every start.
static MET: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// Pipelines whose blob was neither read nor kept for such a sampler.
static UNKEPT: AtomicU64 = AtomicU64::new(0);

fn key(s: &D3D12_STATIC_SAMPLER_DESC) -> Key {
    [
        s.Filter.0 as u32,
        s.AddressU.0 as u32,
        s.AddressV.0 as u32,
        s.AddressW.0 as u32,
        s.MipLODBias.to_bits(),
        s.MaxAnisotropy,
        s.ComparisonFunc.0 as u32,
        s.BorderColor.0 as u32,
        s.MinLOD.to_bits(),
        s.MaxLOD.to_bits(),
        s.ShaderVisibility.0 as u32,
    ]
}

fn sampler(k: &Key, register: u32) -> D3D12_STATIC_SAMPLER_DESC {
    D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER(k[0] as i32),
        AddressU: D3D12_TEXTURE_ADDRESS_MODE(k[1] as i32),
        AddressV: D3D12_TEXTURE_ADDRESS_MODE(k[2] as i32),
        AddressW: D3D12_TEXTURE_ADDRESS_MODE(k[3] as i32),
        MipLODBias: f32::from_bits(k[4]),
        MaxAnisotropy: k[5],
        ComparisonFunc: D3D12_COMPARISON_FUNC(k[6] as i32),
        BorderColor: D3D12_STATIC_BORDER_COLOR(k[7] as i32),
        MinLOD: f32::from_bits(k[8]),
        MaxLOD: f32::from_bits(k[9]),
        ShaderRegister: register,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY(k[10] as i32),
    }
}

fn line(k: &Key) -> String {
    k.iter().map(|w| format!("{w:x}")).collect::<Vec<_>>().join(" ")
}

/// The sampler of a line; `None` for a line that is none (a comment, or one cut short).
fn parse(line: &str) -> Option<Key> {
    let words: Vec<u32> = line.split(' ').map(|w| u32::from_str_radix(w, 16).ok()).collect::<Option<_>>()?;
    words.try_into().ok()
}

/// The samplers of the two lists in their order, each once.
fn known(seed: &str, file: &str) -> Vec<Key> {
    let mut seen = HashSet::new();
    seed.lines().chain(file.lines()).filter_map(parse).filter(|k| seen.insert(*k)).take(MOST).collect()
}

/// Makes the samplers known, in their order. Once, right after the device is made.
pub(crate) fn first(device: &ID3D12Device) {
    if crate::host::on_wine() {
        return;
    }
    let file = super::blobs::dir().and_then(|d| std::fs::read_to_string(d.join(FILE)).ok()).unwrap_or_default();
    ORDER.get_or_init(|| order(device, &known(SEED, &file)));
}

fn order(device: &ID3D12Device, keys: &[Key]) -> Order {
    let all: Vec<_> = keys.iter().enumerate().map(|(n, k)| sampler(k, n as u32)).collect();
    match super::host::root_signature(device, &[], &all, false) {
        Ok((root, _)) => {
            tracing::info!(samplers = keys.len(), "static samplers: made first, in their order");
            Order { places: keys.iter().zip(0..).map(|(k, n)| (*k, n)).collect(), _root: Some(root) }
        }
        Err(e) => {
            tracing::warn!(error = %e, samplers = keys.len(), "static samplers: not made first, no pipeline with one is kept on disk");
            Order { places: HashMap::new(), _root: None }
        }
    }
}

/// The places of `samplers` in this process's order, for a pipeline's name on disk: empty without
/// any, `None` if one has none (the pipeline's blob is then neither read nor kept).
pub(crate) fn places(samplers: &[D3D12_STATIC_SAMPLER_DESC]) -> Option<String> {
    if samplers.is_empty() || crate::host::on_wine() {
        return Some(String::new());
    }
    let keys: Vec<Key> = samplers.iter().map(key).collect();
    let order = ORDER.get();
    let text = order.and_then(|o| text(&o.places, &keys));
    if let Some(o) = order {
        let mut met = MET.lock().unwrap_or_else(|e| e.into_inner());
        for at in keys.iter().filter_map(|k| o.places.get(k)) {
            if !met.contains(at) {
                met.push(*at);
            }
        }
    }
    if text.is_none() {
        UNKEPT.fetch_add(1, Relaxed);
        if let Some(o) = order {
            keys.iter().filter(|k| !o.places.contains_key(*k)).for_each(|k| later(k, o.places.len()));
        }
    }
    text
}

fn text(places: &HashMap<Key, u32>, keys: &[Key]) -> Option<String> {
    let at: Option<Vec<String>> = keys.iter().map(|k| places.get(k).map(u32::to_string)).collect();
    Some(format!(" samplers {}", at?.join(" ")))
}

/// `k` is known from the next start on.
fn later(k: &Key, known: usize) {
    let mut later = LATER.lock().unwrap_or_else(|e| e.into_inner());
    let later = later.get_or_insert_with(HashSet::new);
    if known + later.len() >= MOST || !later.insert(*k) {
        return;
    }
    let kept = super::blobs::dir().map(|d| add(&d.join(FILE), k));
    tracing::info!(
        sampler = %line(k),
        ?kept,
        "static samplers: one the list lacks, known from the next start on; until then the pipelines with it are not kept"
    );
}

fn add(file: &Path, k: &Key) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // (A line of its own even after one that was cut short.)
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(format!("\n{}\n", line(k)).as_bytes())
}

/// For the counts' line of the blobs: samplers made first, those new in this run, and the pipelines
/// not kept for one.
pub(super) fn counts() -> (usize, usize, u64) {
    let later = LATER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, HashSet::len);
    (ORDER.get().map_or(0, |o| o.places.len()), later, UNKEPT.load(Relaxed))
}

/// The samplers' places in the order this run met them ([`MET`]).
pub(super) fn met() -> String {
    let met = MET.lock().unwrap_or_else(|e| e.into_inner());
    met.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places are the lists' order, the seed's first; a line that is no sampler or is there already
    /// takes none, and a sampler without a place leaves the pipeline without a name.
    #[test]
    fn a_place_never_moves() {
        let (a, b, c) = ([1; 11], [2; 11], [3; 11]);
        let seed = format!("# samplers\n{}\n", line(&a));
        let file = format!("\n{}\n\n1 2 3\n{}\n\n{}\n", line(&b), line(&a), line(&c));
        assert_eq!(known(&seed, &file), [a, b, c]);
        assert_eq!(known(&seed, ""), [a]);
        let places: HashMap<Key, u32> = known(&seed, &file).into_iter().zip(0..).collect();
        assert_eq!(text(&places, &[c, a]).as_deref(), Some(" samplers 2 0"));
        assert_eq!(text(&places, &[a, [4; 11]]), None);
    }

    #[test]
    fn a_sampler_is_its_line() {
        let compare = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER(0x95),
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MipLODBias: -0.5,
            ComparisonFunc: D3D12_COMPARISON_FUNC_LESS_EQUAL,
            MaxLOD: 12.0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let k = key(&compare);
        assert_eq!(parse(&line(&k)), Some(k));
        assert_eq!(key(&sampler(&k, 7)), k);
        assert!(SEED.lines().filter_map(parse).count() > 0, "the seed has samplers");
    }

    /// Compares at a texture of 0.7 (both views in one table) with 256 references.
    const COMPARE: &str = "Texture2D<float> t : register(t0); RWByteAddressBuffer o : register(u0);
        SamplerComparisonState s : register(s0);
        [numthreads(256, 1, 1)] void main(uint i : SV_GroupIndex) {
            o.Store(i * 4, asuint(t.SampleCmpLevelZero(s, float2(0.4, 0.4), (i + 0.5) / 256.0)));
        }";

    /// One process of the test below: after `LARP_TEST_SHIFT` other samplers, the program from the
    /// blob at `LARP_TEST_BLOB` (kept there if absent), with the order made first if
    /// `LARP_TEST_FIRST`. Prints how many of 256 compares are right.
    #[test]
    #[ignore = "a process of a_kept_pipeline_compares_rightly_after_other_samplers"]
    fn one_process() {
        use crate::ported::testcard::{Card, word};
        use windows::Win32::Graphics::Dxgi::Common::*;
        let Some(file) = std::env::var_os("LARP_TEST_BLOB").map(std::path::PathBuf::from) else { return };
        let shift: u32 = std::env::var("LARP_TEST_SHIFT").unwrap().parse().unwrap();
        let mut card = Card::new();
        let device = card.device.clone();
        // (The driver's own cache has the right code once it has seen the program, and hides the fault.)
        crate::host::driver_cache_off(&device).expect("the driver's cache off");
        let of = |filter: i32, compare, end: f32| D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER(filter),
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: compare,
            MaxLOD: end,
            ..Default::default()
        };
        let compare = of(0x95, D3D12_COMPARISON_FUNC_LESS_EQUAL, f32::MAX);
        let _first = std::env::var_os("LARP_TEST_FIRST").map(|_| order(&device, &[key(&compare)]));
        let root = |samplers: &[D3D12_STATIC_SAMPLER_DESC]| {
            let range = |kind, at| D3D12_DESCRIPTOR_RANGE1 {
                RangeType: kind,
                NumDescriptors: 1,
                OffsetInDescriptorsFromTableStart: at,
                ..Default::default()
            };
            let ranges = [range(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 0), range(D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1)];
            let table = D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 2, pDescriptorRanges: ranges.as_ptr() },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            };
            super::super::host::root_signature(&device, &[table], samplers, true).expect("a root signature").0
        };
        let _others: Vec<_> =
            (0..shift).map(|n| root(&[of(0x15, D3D12_COMPARISON_FUNC_NEVER, 1.0 + n as f32)])).collect();
        let root = root(&[compare]);
        let code = crate::host::compile(COMPARE, windows::core::s!("main"), windows::core::s!("cs_5_1")).expect("compiled");
        let blob = std::fs::read(&file).unwrap_or_default();
        // SAFETY: plain creations, a clear and a dispatch on our list, run before anything is let go.
        unsafe {
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                CachedPSO: D3D12_CACHED_PIPELINE_STATE {
                    pCachedBlob: if blob.is_empty() { std::ptr::null() } else { blob.as_ptr().cast() },
                    CachedBlobSizeInBytes: blob.len(),
                },
                ..Default::default()
            };
            let pso: ID3D12PipelineState = device.CreateComputePipelineState(&desc).expect("a pipeline");
            if blob.is_empty() {
                let b = pso.GetCachedBlob().expect("a blob");
                std::fs::write(&file, std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()))
                    .expect("kept");
            }
            let heap = |kind, n, flags| -> ID3D12DescriptorHeap {
                device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: n, Flags: flags, NodeMask: 0 })
                    .expect("a heap")
            };
            let views = heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 2, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE);
            let targets = heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1, D3D12_DESCRIPTOR_HEAP_FLAG_NONE);
            let place = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let picture = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 64,
                Height: 64,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let mut texture: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(&place, D3D12_HEAP_FLAG_NONE, &picture, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut texture)
                .expect("a texture");
            let texture = texture.expect("a texture");
            let target = targets.GetCPUDescriptorHandleForHeapStart();
            device.CreateRenderTargetView(&texture, None, target);
            card.list.ClearRenderTargetView(target, &[0.7; 4], None);
            card.list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                        pResource: std::mem::transmute_copy(&texture),
                        Subresource: 0,
                        StateBefore: D3D12_RESOURCE_STATE_RENDER_TARGET,
                        StateAfter: D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    }),
                },
                ..Default::default()
            }]);
            let (out, data, _) = card.shared(1024);
            let at = views.GetCPUDescriptorHandleForHeapStart();
            device.CreateShaderResourceView(&texture, None, at);
            let words = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV { NumElements: 256, Flags: D3D12_BUFFER_UAV_FLAG_RAW, ..Default::default() },
                },
            };
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let second = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: at.ptr + step };
            device.CreateUnorderedAccessView(&out, None::<&ID3D12Resource>, Some(&words), second);
            card.list.SetDescriptorHeaps(&[Some(views.clone())]);
            card.list.SetComputeRootSignature(&root);
            card.list.SetPipelineState(&pso);
            card.list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
            card.list.Dispatch(1, 1, 1);
            card.run();
            let want = |n: usize| if (n as f32 + 0.5) / 256.0 <= 0.7 { 1.0 } else { 0.0 };
            let right = (0..256).filter(|&n| f32::from_bits(word(data, n)) == want(n)).count();
            println!("right: {right}; loaded: {}", !blob.is_empty());
        }
    }

    /// A kept pipeline compares rightly in a process that met other samplers before, once the order
    /// is made first; what it prints says whether the driver still needs it.
    #[test]
    fn a_kept_pipeline_compares_rightly_after_other_samplers() {
        let dir = std::env::current_exe().unwrap().with_file_name(format!("samplers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |blob: &str, shift: u32, first: bool| {
            let mut c = std::process::Command::new(std::env::current_exe().unwrap());
            c.args(["--exact", "pipeline::samplers::tests::one_process", "--ignored", "--nocapture"]);
            c.env("LARP_TEST_BLOB", dir.join(blob)).env("LARP_TEST_SHIFT", shift.to_string()).env_remove("LARP_TEST_FIRST");
            if first {
                c.env("LARP_TEST_FIRST", "1");
            }
            let out = String::from_utf8_lossy(&c.output().expect("run").stdout).into_owned();
            let at = out.find("right: ").unwrap_or_else(|| panic!("no answer: {out}"));
            out[at..].lines().next().unwrap().to_owned()
        };
        let kept = [run("first", 0, true), run("first", 3, true), run("first", 7, true)];
        let without = [run("none", 0, false), run("none", 3, false)];
        std::fs::remove_dir_all(&dir).unwrap();
        println!("the order made first: {kept:?}; without: {without:?}");
        assert_eq!(kept, ["right: 256; loaded: false", "right: 256; loaded: true", "right: 256; loaded: true"]);
    }

    /// Writes `seed/samplers.txt` from `LARP_CENSUS_DIR` (a cache's `pipelines` folder, only read):
    /// every sampler of the pipelines listed there, with the replacement shaders' of both settings.
    /// Samplers already in the seed keep their places.
    #[test]
    #[ignore = "reads the user's pipeline lists and writes the seed"]
    fn write_the_samplers() {
        let Some(dir) = std::env::var_os("LARP_CENSUS_DIR").map(std::path::PathBuf::from) else { return };
        crate::shader_replace::open().expect("the replacements' folder");
        let list = super::super::created::list_of(&dir);
        let containers = super::super::created::containers_of(&dir);
        let mut all: HashMap<&str, &str> = HashMap::new();
        list.iter().flat_map(|l| &l.shaders).for_each(|(s, h)| {
            all.insert(h, s);
        });
        let all: Vec<_> = all.into_iter().collect();
        let found = Mutex::new((HashSet::<Key>::new(), HashSet::<String>::new()));
        for off in [false, true] {
            crate::nort::set(!off);
            let next = std::sync::atomic::AtomicUsize::new(0);
            std::thread::scope(|s| {
                for _ in 0..12 {
                    s.spawn(|| {
                        while let Some(&(hash, stage)) = all.get(next.fetch_add(1, Relaxed)) {
                            let Some(c) = containers.get(hash) else { continue };
                            let shader = super::super::fresh_shader(stage_of(stage), c);
                            let Some(t) = shader.translated() else { continue };
                            let visible = visibility_of(stage, &t.host.dxil);
                            let mut found = found.lock().unwrap();
                            for s in &t.host.static_samplers {
                                found.0.insert(key(&super::super::host::static_sampler(s, 0, visible)));
                                found.1.insert(hash.to_owned());
                            }
                        }
                    });
                }
            });
        }
        let (found, users) = found.into_inner().unwrap();
        let mut keys = known(SEED, "");
        let mut new: Vec<Key> = found.into_iter().filter(|k| !keys.contains(k)).collect();
        new.sort_unstable();
        keys.extend(&new);
        let uses = list.iter().filter(|l| l.shaders.iter().any(|(_, h)| users.contains(h))).count();
        println!("samplers: {} ({} new), in {} of {} programs and {uses} of {} pipelines", keys.len(), new.len(), users.len(), all.len(), list.len());
        let text: String = keys.iter().map(|k| line(k) + "\n").collect();
        let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/pipeline/seed/samplers.txt");
        std::fs::write(at, format!("# The title's static samplers, in the order they are made (../samplers.rs). Only ever added to at the end.\n{text}")).unwrap();
    }

    /// As `HostPipeline::new` has it.
    fn visibility_of(stage: &str, dxil: &[u8]) -> D3D12_SHADER_VISIBILITY {
        match stage {
            "mesh" if larp_shader::emit::is_vertex(dxil) => D3D12_SHADER_VISIBILITY_VERTEX,
            "vertex" => D3D12_SHADER_VISIBILITY_VERTEX,
            "pixel" => D3D12_SHADER_VISIBILITY_PIXEL,
            "mesh" => D3D12_SHADER_VISIBILITY_MESH,
            _ => D3D12_SHADER_VISIBILITY_ALL,
        }
    }

    fn stage_of(stage: &str) -> &'static str {
        ["vertex", "pixel", "compute", "mesh", "geometry", "hull", "domain", "amplification"]
            .into_iter()
            .find(|s| *s == stage)
            .unwrap_or("compute")
    }
}
