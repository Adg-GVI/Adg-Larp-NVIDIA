// C4CARD. SPDX-License-Identifier: GPL-3.0-or-later
//! What one mesh draw or dispatch costs the card, by what changes before it and by what the mesh program declares
//! (docs/topics/core3-card.md "What a draw costs, by itself"). A measurement, run by hand:
//! `cargo test -p larp-gpu --lib -- --ignored c4card_front_bench --nocapture`, under Nsight Systems' counter sampling to see
//! which part of the card is busy in each step. Each step runs one list again and again for [`LONG`], then the card rests.
//! With `LARP_FRONT_OUT=<file>` a line a step: its begin and end in ns since 1970, draws a list, ns a draw, its name.

use std::fmt::Write as _;
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use crate::ported::testcard::{Card, buffer_desc};

mod builds;
mod recording;

const LONG: Duration = Duration::from_millis(260);
const REST: Duration = Duration::from_millis(90);
const DRAWS: u32 = 8192;
/// The room of a set of constants, and how many there are.
const STEP: u64 = 256;
const SETS: u64 = 1024;

/// A mesh program of 128 threads with `ATTR` attributes: `VERTS` and `PRIMS` declared, `SAID` told to the card, `USED` drawn.
/// `CHAIN` reads of `T` before it, each where the last one says (under the mask `k[3].x`), and `CODE` times two instructions more.
const MESH: &str = r#"
#ifndef CHAIN
#define CHAIN 0
#endif
#ifndef CODE
#define CODE 0
#endif
#ifndef SALT
#define SALT 1
#endif
#ifndef THREADS
#define THREADS 128
#endif
cbuffer K : register(b0) { uint4 k[4]; }
cbuffer A : register(b1) { float4 a[16]; }
cbuffer B : register(b2) { float4 b[16]; }
ByteAddressBuffer T : register(t1);
struct V { float4 p : SV_Position; float4 x[ATTR] : X; };
struct P { bool cull : SV_CullPrimitive; };
[numthreads(THREADS, 1, 1)] [outputtopology("triangle")]
void main(uint3 g : SV_GroupID, uint i : SV_GroupIndex, out vertices V v[VERTS], out indices uint3 t[PRIMS], out primitives P q[PRIMS]) {
  uint x = 0;
#if CHAIN
  x = (g.x + k[0].x * 64 + 1) * 2654435761u;
  [loop] for (uint c = 0; c < CHAIN; c++) x = (x ^ (T.Load((x & k[3].x & ~1023) + i * 8) + (x >> 15))) * 1664525u + 1013904223u;
#endif
#if CODE
  [unroll] for (uint c = 0; c < CODE; c++) x = (x ^ (c * 0x9E3779B9u + SALT)) * 2654435761u;
#endif
#ifdef MARK
  x += MARK * (k[3].w + g.x);
#endif
  SetMeshOutputCounts(SAID, SAID);
  if (i < SAID) {
    float2 at = float2(((g.x * 11 + k[0].x) & 255) + ((i * 37) & 3), ((g.x * 23 + k[1].y) & 255) + ((i * 91) & 3)) / 128.0 - 1.0;
    V o;
    o.p = float4(at + a[i & 15].xy * 0.001, x == 12345 ? 0.25 : 0.5, 1);
    for (uint n = 0; n < ATTR; n++) o.x[n] = a[(i + n) & 15] + b[(n + k[2].z) & 15] * asfloat(T.Load(((i + n) & 63) * 4));
    v[i] = o;
    t[i] = uint3(i, (i + 1) % USED, (i + 2) % USED);
    q[i].cull = i >= USED;
  }
}
"#;
const PIXEL: &str = r#"
struct V { float4 p : SV_Position; float4 x[ATTR] : X; };
#ifndef TINT
#define TINT 0
#endif
float4 main(V v) : SV_Target { float4 s = TINT; for (uint n = 0; n < ATTR; n++) s += v.x[n]; return s; }
"#;
const COMPUTE: &str = r#"
cbuffer K : register(b0) { uint4 k[4]; }
cbuffer A : register(b1) { float4 a[16]; }
RWByteAddressBuffer U : register(u1);
[numthreads(64, 1, 1)] void main(uint3 i : SV_DispatchThreadID) { U.Store((i.x & 1023) * 4, asuint(a[i.x & 15].x) + k[0].x); }
"#;

pub(crate) fn compiled(source: &str, target: &str, defines: &[(&str, u32)]) -> Vec<u8> {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static MADE: AtomicU64 = AtomicU64::new(0);
    let exe = std::env::current_exe().expect("the test's path");
    let dir = exe.parent().expect("its folder").join(format!("c4card-front-{}-{}", std::process::id(), MADE.fetch_add(1, Relaxed)));
    std::fs::create_dir_all(&dir).expect("made");
    let (from, to) = (dir.join("a.hlsl"), dir.join("a.dxil"));
    std::fs::write(&from, source).expect("written");
    let dxc = std::env::var_os("DXC").expect("DXC: the compiler's path");
    let mut run = std::process::Command::new(dxc);
    run.args(["-nologo", "-T", target, "-E", "main", "-HV", "2021", "-O3"]);
    for (name, value) in defines {
        run.args(["-D", &format!("{name}={value}")]);
    }
    let run = run.arg(&from).arg("-Fo").arg(&to).output().expect("dxc runs");
    let code = std::fs::read(&to);
    std::fs::remove_dir_all(&dir).ok();
    assert!(run.status.success(), "dxc: {}", String::from_utf8_lossy(&run.stderr));
    code.expect("compiled")
}

#[repr(C, align(8))]
struct Sub<T>(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, T);

struct Bench {
    card: Card,
    list: ID3D12GraphicsCommandList6,
    root: ID3D12RootSignature,
    compute_root: ID3D12RootSignature,
    queries: ID3D12QueryHeap,
    times: (ID3D12Resource, *mut u8, u64),
    hz: f64,
    target: D3D12_CPU_DESCRIPTOR_HANDLE,
    constants: ID3D12Resource,
    data: ID3D12Resource,
    out: String,
    /// The pixel programs compiled, by their attributes.
    pixels: std::cell::RefCell<std::collections::HashMap<u32, Vec<u8>>>,
}

/// A program's code; none: a null pointer (an empty slice's address is not null, and the runtime reads from any that is not).
fn code(bytes: &[u8]) -> D3D12_SHADER_BYTECODE {
    let at = if bytes.is_empty() { std::ptr::null() } else { bytes.as_ptr() };
    D3D12_SHADER_BYTECODE { pShaderBytecode: at.cast(), BytecodeLength: bytes.len() }
}

/// Constants at b0, constant views at b1 and b2, a raw view at t1 (a writable one at u1): as `pipeline::host` lays them out.
fn root(device: &ID3D12Device, compute: bool) -> ID3D12RootSignature {
    root_seen(device, compute, 16, D3D12_SHADER_VISIBILITY_ALL)
}

/// The same with `words` constants, seen by `seen`.
fn root_seen(device: &ID3D12Device, compute: bool, words: u32, seen: D3D12_SHADER_VISIBILITY) -> ID3D12RootSignature {
    let view = |kind, slot| D3D12_ROOT_PARAMETER1 {
        ParameterType: kind,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: slot, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
        },
        ShaderVisibility: seen,
    };
    let params = [
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: words },
            },
            ShaderVisibility: seen,
        },
        view(D3D12_ROOT_PARAMETER_TYPE_CBV, 1),
        view(D3D12_ROOT_PARAMETER_TYPE_CBV, 2),
        view(if compute { D3D12_ROOT_PARAMETER_TYPE_UAV } else { D3D12_ROOT_PARAMETER_TYPE_SRV }, 1),
    ];
    crate::pipeline::host::root_signature(device, &params, &[], compute).expect("a root signature").0
}

/// The number of a group from a stream with one a drawn instance.
fn group_input() -> D3D12_INPUT_ELEMENT_DESC {
    D3D12_INPUT_ELEMENT_DESC {
        SemanticName: windows::core::s!("GROUP"),
        Format: DXGI_FORMAT_R32_UINT,
        InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_INSTANCE_DATA,
        InstanceDataStepRate: 1,
        ..Default::default()
    }
}

impl Bench {
    fn new() -> Bench {
        use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
        // SAFETY: a setting of this process: a crash ends it, where Windows' window would hold it, and the machine's build lock with it.
        unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
        let card = Card::new();
        let device = card.device.clone();
        let list: ID3D12GraphicsCommandList6 = card.list.cast().expect("mesh lists");
        let (root, compute_root) = (root(&device, false), root(&device, true));
        let times = card.shared(64);
        // SAFETY: plain creations on our device; the descriptors live through the calls.
        unsafe {
            let mut queries: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut queries)
                .expect("queries");
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default() })
                .expect("a heap");
            let mut target: Option<ID3D12Resource> = None;
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 256,
                Height: 256,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            device
                .CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut target)
                .expect("a target");
            let target = target.expect("a target");
            let at = heap.GetCPUDescriptorHandleForHeapStart();
            device.CreateRenderTargetView(&target, None, at);
            // (Both live as long as the process: the bench is all there is in it.)
            std::mem::forget((heap, target));
            let hz = card.queue.GetTimestampFrequency().expect("a clock") as f64;
            let constants = buffer(&card, D3D12_HEAP_TYPE_DEFAULT, STEP * SETS, false);
            let data = buffer(&card, D3D12_HEAP_TYPE_DEFAULT, 1 << 16, true);
            Bench { card, list, root, compute_root, queries: queries.expect("queries"), times, hz, target: at, constants, data, out: String::new(), pixels: Default::default() }
        }
    }

    fn mesh(&self, defines: &[(&str, u32)]) -> ID3D12PipelineState {
        let attributes: Vec<_> = defines.iter().copied().filter(|d| d.0 == "ATTR").collect();
        let ps = self.pixels.borrow_mut().entry(attributes[0].1).or_insert_with(|| compiled(PIXEL, "ps_6_6", &attributes)).clone();
        self.mesh_of(&compiled(MESH, "ms_6_6", defines), &ps, 0)
    }

    /// The pipeline of a mesh and a pixel program (none: empty), its depth bias `bias`.
    fn mesh_of(&self, ms: &[u8], ps: &[u8], bias: i32) -> ID3D12PipelineState {
        #[repr(C)]
        struct Stream {
            root: Sub<*mut std::ffi::c_void>,
            ms: Sub<D3D12_SHADER_BYTECODE>,
            ps: Sub<D3D12_SHADER_BYTECODE>,
            raster: Sub<D3D12_RASTERIZER_DESC>,
            depth: Sub<D3D12_DEPTH_STENCIL_DESC>,
            targets: Sub<D3D12_RT_FORMAT_ARRAY>,
        }
        let mut formats = [DXGI_FORMAT_UNKNOWN; 8];
        formats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        let mut stream = Stream {
            root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, self.root.as_raw()),
            ms: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, code(ms)),
            ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, code(ps)),
            raster: Sub(
                D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER,
                D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), DepthBias: bias, ..Default::default() },
            ),
            depth: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL, D3D12_DEPTH_STENCIL_DESC::default()),
            targets: Sub(
                D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS,
                D3D12_RT_FORMAT_ARRAY { RTFormats: formats, NumRenderTargets: 1 },
            ),
        };
        let desc = D3D12_PIPELINE_STATE_STREAM_DESC { SizeInBytes: size_of::<Stream>(), pPipelineStateSubobjectStream: (&raw mut stream).cast() };
        // SAFETY: whole subobjects pointing at live data.
        unsafe { self.card.device.cast::<ID3D12Device2>().expect("streams").CreatePipelineState(&desc) }.expect("a mesh pipeline")
    }

    /// The pipeline of a vertex and a pixel program.
    fn vertex_of(&self, vs: &[u8], ps: &[u8]) -> ID3D12PipelineState {
        self.vertex_with(vs, ps, &[], 0)
    }

    /// The same whose vertex program takes the number of its group from a stream with one a drawn instance.
    fn grouped_of(&self, vs: &[u8], ps: &[u8]) -> ID3D12PipelineState {
        self.vertex_with(vs, ps, &[group_input()], 0)
    }

    fn vertex_with(&self, vs: &[u8], ps: &[u8], inputs: &[D3D12_INPUT_ELEMENT_DESC], bias: i32) -> ID3D12PipelineState {
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            InputLayout: D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: inputs.as_ptr(), NumElements: inputs.len() as u32 },
            // SAFETY: a borrowed pointer, not released by the description.
            pRootSignature: unsafe { std::mem::transmute_copy(&self.root) },
            VS: code(vs),
            PS: code(ps),
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), DepthBias: bias, ..Default::default() },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        desc.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        // SAFETY: live objects and code.
        unsafe { self.card.device.CreateGraphicsPipelineState(&desc) }.expect("a vertex pipeline")
    }

    fn compute(&self) -> ID3D12PipelineState {
        let cs = compiled(COMPUTE, "cs_6_6", &[]);
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer, not released by the description.
            pRootSignature: unsafe { std::mem::transmute_copy(&self.compute_root) },
            CS: code(&cs),
            ..Default::default()
        };
        // SAFETY: live objects.
        unsafe { self.card.device.CreateComputePipelineState(&desc) }.expect("a compute pipeline")
    }

    fn signature(&self, kind: D3D12_INDIRECT_ARGUMENT_TYPE) -> ID3D12CommandSignature {
        self.signature_of(kind, 12)
    }

    fn signature_of(&self, kind: D3D12_INDIRECT_ARGUMENT_TYPE, stride: u32) -> ID3D12CommandSignature {
        let argument = D3D12_INDIRECT_ARGUMENT_DESC { Type: kind, ..Default::default() };
        let desc = D3D12_COMMAND_SIGNATURE_DESC { ByteStride: stride, NumArgumentDescs: 1, pArgumentDescs: &argument, NodeMask: 0 };
        let mut made: Option<ID3D12CommandSignature> = None;
        // SAFETY: a signature of one argument, which needs no root signature.
        unsafe { self.card.device.CreateCommandSignature(&desc, None, &mut made) }.expect("a signature");
        made.expect("a signature")
    }

    /// Runs the list `record` makes, over and over for [`LONG`], and says what one of its `draws` took.
    fn step(&mut self, name: &str, compute: bool, draws: u32, record: impl Fn(&ID3D12GraphicsCommandList6, u32)) {
        let l = &self.list;
        // SAFETY: an open list of ours; everything named lives as long as the bench.
        unsafe {
            l.EndQuery(&self.queries, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            self.ready(compute);
            for k in 0..draws {
                record(l, k);
            }
            l.EndQuery(&self.queries, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            l.ResolveQueryData(&self.queries, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &self.times.0, 0);
            l.Close().expect("closed");
        }
        let raw = Some(l.cast::<ID3D12CommandList>().expect("a list"));
        let since = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).expect("after 1970").as_nanos();
        let (begin, began, mut took) = (SystemTime::now(), Instant::now(), Vec::new());
        while began.elapsed() < LONG {
            self.card.again(raw.clone());
            // SAFETY: the two times the list wrote, which has run.
            let [a, b] = unsafe { self.times.1.cast::<[u64; 2]>().read_volatile() };
            took.push((b - a) as f64 * 1e9 / self.hz);
        }
        let end = SystemTime::now();
        self.card.reopen();
        took.sort_by(f64::total_cmp);
        let each = took[took.len() / 2] / f64::from(draws);
        println!("{each:9.1} ns  {name}  ({} times {draws})", took.len());
        _ = writeln!(self.out, "{} {} {draws} {each:.1} {name}", since(begin), since(end));
        std::thread::sleep(REST);
    }

    /// What the draws `record` makes start, run once: vertex or mesh program runs, and triangles past them.
    fn started(&mut self, draws: u32, record: impl Fn(&ID3D12GraphicsCommandList6, u32)) -> [u64; 2] {
        let l = self.list.clone();
        // SAFETY: an open list of ours; everything named lives until it has run.
        let read = unsafe {
            let mut heap: Option<ID3D12QueryHeap> = None;
            let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS, Count: 1, NodeMask: 0 };
            self.card.device.CreateQueryHeap(&desc, &mut heap).expect("queries");
            let heap = heap.expect("queries");
            let (to, read, _) = self.card.shared(256);
            self.ready(false);
            l.BeginQuery(&heap, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, 0);
            for k in 0..draws {
                record(&l, k);
            }
            l.EndQuery(&heap, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, 0);
            l.ResolveQueryData(&heap, D3D12_QUERY_TYPE_PIPELINE_STATISTICS, 0, 1, &to, 0);
            self.card.run();
            read.cast::<D3D12_QUERY_DATA_PIPELINE_STATISTICS>().read_volatile()
        };
        [read.VSInvocations, read.CInvocations]
    }

    /// The state a step's draws (`compute`: dispatches) begin with.
    fn ready(&self, compute: bool) {
        let l = &self.list;
        let at = |k: u64| unsafe { self.constants.GetGPUVirtualAddress() } + k * STEP;
        // SAFETY: an open list of ours; everything named lives as long as the bench.
        unsafe {
            let data = self.data.GetGPUVirtualAddress();
            let words = [0u32; 16];
            if compute {
                l.SetComputeRootSignature(&self.compute_root);
                l.SetComputeRoot32BitConstants(0, 16, words.as_ptr().cast(), 0);
                l.SetComputeRootConstantBufferView(1, at(0));
                l.SetComputeRootConstantBufferView(2, at(1));
                l.SetComputeRootUnorderedAccessView(3, data);
            } else {
                l.SetGraphicsRootSignature(&self.root);
                l.SetGraphicsRoot32BitConstants(0, 16, words.as_ptr().cast(), 0);
                l.SetGraphicsRootConstantBufferView(1, at(0));
                l.SetGraphicsRootConstantBufferView(2, at(1));
                l.SetGraphicsRootShaderResourceView(3, data);
                l.OMSetRenderTargets(1, Some(&self.target), false, None);
                l.RSSetViewports(&[D3D12_VIEWPORT { Width: 256.0, Height: 256.0, MaxDepth: 1.0, ..Default::default() }]);
                l.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: 256, bottom: 256 }]);
            }
        }
    }
}

/// A buffer of small numbers in memory of the kind given.
fn buffer(card: &Card, kind: D3D12_HEAP_TYPE, size: u64, written: bool) -> ID3D12Resource {
    let props = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
    let flags = if written { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE };
    let state = if kind == D3D12_HEAP_TYPE_UPLOAD { D3D12_RESOURCE_STATE_GENERIC_READ } else { D3D12_RESOURCE_STATE_COMMON };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation.
    unsafe { card.device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &buffer_desc(size, flags), state, None, &mut made) }.expect("a buffer");
    made.expect("a buffer")
}

/// Records of `[x, 1, 1]`, 12 bytes each.
fn records(b: &mut Bench, kind: D3D12_HEAP_TYPE, x: u32) -> ID3D12Resource {
    let size = u64::from(DRAWS) * 12;
    let words: Vec<u32> = (0..DRAWS).flat_map(|_| [x, 1, 1]).collect();
    let fill = |to: &ID3D12Resource| unsafe {
        let mut data = std::ptr::null_mut();
        to.Map(0, None, Some(&mut data)).expect("mapped");
        std::ptr::copy_nonoverlapping(words.as_ptr(), data.cast::<u32>(), words.len());
        to.Unmap(0, None);
    };
    let made = buffer(&b.card, kind, size, false);
    if kind == D3D12_HEAP_TYPE_DEFAULT {
        let from = buffer(&b.card, D3D12_HEAP_TYPE_UPLOAD, size, false);
        fill(&from);
        // SAFETY: the open list, two live buffers of one size; run and waited for before `from` goes.
        unsafe { b.card.list.CopyBufferRegion(&made, 0, &from, 0, size) };
        b.card.run();
    } else {
        fill(&made);
    }
    made
}

#[test]
#[ignore = "a measurement on the card, about 15 s; run by hand (DXC: the compiler)"]
fn c4card_front_bench() {
    let mut b = Bench::new();
    let small = [("ATTR", 6), ("VERTS", 40), ("PRIMS", 40), ("SAID", 40), ("USED", 40)];
    let with = |declared, said| [("ATTR", 6), ("VERTS", declared), ("PRIMS", declared), ("SAID", said), ("USED", 40)];
    let p = b.mesh(&small);
    // Sixteen pipelines of the same work whose code differs (the attributes' number does not matter to the front end).
    let many: Vec<_> = (0..16).map(|k| b.mesh(&[("ATTR", 6), ("VERTS", 40), ("PRIMS", 40), ("SAID", 40), ("USED", 40 - k)])).collect();
    let mesh = b.signature(D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH_MESH);
    let (one, none) = (records(&mut b, D3D12_HEAP_TYPE_DEFAULT, 1), records(&mut b, D3D12_HEAP_TYPE_DEFAULT, 0));
    let (near, far) = (records(&mut b, D3D12_HEAP_TYPE_GPU_UPLOAD, 1), records(&mut b, D3D12_HEAP_TYPE_UPLOAD, 1));
    // SAFETY (all steps): calls into an open list of ours with live objects; offsets inside the buffers.
    let base = unsafe { b.constants.GetGPUVirtualAddress() };
    let set = |k: u32| base + (u64::from(k) % SETS) * STEP;
    let args = |l: &ID3D12GraphicsCommandList6, from: &ID3D12Resource, k: u32| unsafe { l.ExecuteIndirect(&mesh, 1, from, u64::from(k) * 12, None, 0) };
    let words = |l: &ID3D12GraphicsCommandList6, k: u32, n: u32| unsafe {
        let w = [k; 16];
        l.SetGraphicsRoot32BitConstants(0, n, w.as_ptr().cast(), 0);
    };
    let first = |l: &ID3D12GraphicsCommandList6, k: u32, p: &ID3D12PipelineState| {
        if k == 0 {
            unsafe { l.SetPipelineState(p) };
        }
    };
    for round in 1..=2 {
        println!("round {round}: one group a draw");
        b.step("direct, nothing changes", false, DRAWS, |l, k| unsafe { first(l, k, &p); l.DispatchMesh(1, 1, 1) });
        b.step("direct, 4 root constants", false, DRAWS, |l, k| unsafe { first(l, k, &p); words(l, k, 4); l.DispatchMesh(1, 1, 1) });
        b.step("direct, 16 root constants", false, DRAWS, |l, k| unsafe { first(l, k, &p); words(l, k, 16); l.DispatchMesh(1, 1, 1) });
        b.step("direct, a root constant view", false, DRAWS, |l, k| unsafe {
            first(l, k, &p);
            l.SetGraphicsRootConstantBufferView(1, set(k));
            l.DispatchMesh(1, 1, 1)
        });
        b.step("direct, two root constant views", false, DRAWS, |l, k| unsafe {
            first(l, k, &p);
            l.SetGraphicsRootConstantBufferView(1, set(k));
            l.SetGraphicsRootConstantBufferView(2, set(k + 1));
            l.DispatchMesh(1, 1, 1)
        });
        b.step("direct, a root raw view", false, DRAWS, |l, k| unsafe {
            first(l, k, &p);
            l.SetGraphicsRootShaderResourceView(3, set(k));
            l.DispatchMesh(1, 1, 1)
        });
        b.step("indirect, nothing changes, records on the card", false, DRAWS, |l, k| { first(l, k, &p); args(l, &one, k) });
        b.step("indirect, records on the card, mapped", false, DRAWS, |l, k| { first(l, k, &p); args(l, &near, k) });
        b.step("indirect, records in the PC's memory", false, DRAWS, |l, k| { first(l, k, &p); args(l, &far, k) });
        b.step("indirect, empty records", false, DRAWS, |l, k| { first(l, k, &p); args(l, &none, k) });
        b.step("indirect, 64 records a call", false, DRAWS / 64, |l, k| unsafe {
            first(l, k, &p);
            l.ExecuteIndirect(&mesh, 64, &one, u64::from(k) * 768, None, 0)
        });
        b.step("indirect, 16 root constants, two constant views", false, DRAWS, |l, k| unsafe {
            first(l, k, &p);
            words(l, k, 16);
            l.SetGraphicsRootConstantBufferView(1, set(k));
            l.SetGraphicsRootConstantBufferView(2, set(k + 1));
            args(l, &one, k)
        });
        b.step("direct, 2 pipelines by turns", false, DRAWS, |l, k| unsafe { l.SetPipelineState(&many[k as usize % 2]); l.DispatchMesh(1, 1, 1) });
        b.step("direct, 16 pipelines by turns", false, DRAWS, |l, k| unsafe { l.SetPipelineState(&many[k as usize % 16]); l.DispatchMesh(1, 1, 1) });
        b.step("indirect, 16 pipelines by turns", false, DRAWS, |l, k| unsafe { l.SetPipelineState(&many[k as usize % 16]); args(l, &one, k) });
        println!("round {round}: many groups a draw, 40 triangles each");
        for (declared, said) in [(40, 40), (128, 40), (128, 128)] {
            let q = b.mesh(&with(declared, said));
            b.step(&format!("64 groups, {declared} declared, {said} told"), false, DRAWS / 8, |l, k| unsafe { first(l, k, &q); l.DispatchMesh(64, 1, 1) });
            b.step(&format!("1 group, {declared} declared, {said} told"), false, DRAWS, |l, k| unsafe { first(l, k, &q); l.DispatchMesh(1, 1, 1) });
        }
        println!("round {round}: dispatches of one group");
        let c = b.compute();
        let dispatch = b.signature(D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH);
        let wait = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
        b.step("dispatch, nothing changes", true, DRAWS, |l, k| unsafe { first(l, k, &c); l.Dispatch(1, 1, 1) });
        b.step("dispatch, 16 root constants, a constant view", true, DRAWS, |l, k| unsafe {
            first(l, k, &c);
            let w = [k; 16];
            l.SetComputeRoot32BitConstants(0, 16, w.as_ptr().cast(), 0);
            l.SetComputeRootConstantBufferView(1, set(k));
            l.Dispatch(1, 1, 1)
        });
        b.step("dispatch, a wait between", true, DRAWS / 4, |l, k| unsafe { first(l, k, &c); l.Dispatch(1, 1, 1); l.ResourceBarrier(std::slice::from_ref(&wait)) });
        b.step("dispatch, indirect", true, DRAWS, |l, k| unsafe { first(l, k, &c); l.ExecuteIndirect(&dispatch, 1, &one, u64::from(k) * 12, None, 0) });
        b.step("dispatch, indirect, a wait between", true, DRAWS / 4, |l, k| unsafe {
            first(l, k, &c);
            l.ExecuteIndirect(&dispatch, 1, &one, u64::from(k) * 12, None, 0);
            l.ResourceBarrier(std::slice::from_ref(&wait))
        });
    }
    if let Some(to) = std::env::var_os("LARP_FRONT_OUT") {
        std::fs::write(to, &b.out).expect("written");
    }
}

/// Chains of products under the title's zero rule (0 times anything is +0), written as `FORM` says, some with a sum behind each.
/// With `CHECK`: every pair of the sixteen numbers at the buffer's start, the product's bits written behind them.
const ZERO_RULE: &str = r#"
cbuffer K : register(b0) { float4 k[4]; }
RWByteAddressBuffer U : register(u1);
float rule(float a, float b) {
#if FORM == 0
  precise float r = a * b;
#elif FORM == 1
  precise float m = a * b;
  precise float r = select(or(a == 0, b == 0), 0.0, m);
#elif FORM == 2
  precise float x = select(b == 0, 0.0, a);
  precise float y = select(a == 0, 0.0, b);
  precise float r = x * y;
#elif FORM == 3
  precise float m = a * b;
  precise float r = select(min(abs(a), abs(b)) == 0, 0.0, m);
#elif FORM == 4
  precise float x = select(b == 0, 0.0, a);
  precise float y = select(a == 0, 0.0, b);
  precise float m = x * y;
  precise float r = m + 0.0;
#elif FORM == 5
  precise float r = mad(a, b, 0.0);
#endif
  return r;
}
[numthreads(64, 1, 1)] void main(uint3 i : SV_DispatchThreadID) {
#if CHECK
  if (i.x < 256) U.Store(256 + i.x * 4, asuint(rule(asfloat(U.Load((i.x >> 4) * 4)), asfloat(U.Load((i.x & 15) * 4)))));
#else
  precise float4 x = k[0] + (i.x & 7) * k[1];
  [unroll] for (uint n = 0; n < 96; n++) {
    precise float4 b = k[2 + (n & 1)];
    x.x = rule(x.x, b.x + x.w);
    x.y = rule(x.y, b.y + x.x);
    x.z = rule(x.z, b.z + x.y);
    x.w = rule(x.w, b.w + x.z);
#if SUM
    x += k[1].wzyx;
#endif
  }
  if (x.x + x.y + x.z + x.w == 12345.0) U.Store(4096, asuint(x.x));
#endif
}
"#;

#[test]
#[ignore = "a measurement on the card, some seconds; run by hand (DXC: the compiler)"]
fn c4card_zero_rule_bench() {
    const FORMS: [&str; 6] = [
        "plain product",
        "ours: product, two compares, or, select",
        "each factor 0 where the other is",
        "product, the smaller size compared",
        "each factor 0 where the other is, + 0",
        "product + 0 (fused)",
    ];
    let special = [
        0.0f32, -0.0, 1.0, -1.5, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, f32::from_bits(1), f32::from_bits(0x8000_0001), f32::MAX, -f32::MAX,
        f32::MIN_POSITIVE, -f32::MIN_POSITIVE, 1e-30, -1e30, 0.1,
    ];
    let mut b = Bench::new();
    let (_kept, data, at) = b.card.shared(8192);
    let numbers = |form: u32, check: u32, sum: u32| compiled(ZERO_RULE, "cs_6_6", &[("FORM", form), ("CHECK", check), ("SUM", sum)]);
    let made = |b: &Bench, cs: Vec<u8>| -> ID3D12PipelineState {
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer, not released by the description.
            pRootSignature: unsafe { std::mem::transmute_copy(&b.compute_root) },
            CS: code(&cs),
            ..Default::default()
        };
        // SAFETY: live objects.
        unsafe { b.card.device.CreateComputePipelineState(&desc) }.expect("a compute pipeline")
    };
    // SAFETY (all of it): an open list of ours, live objects, offsets inside the mapped buffer.
    unsafe {
        for (k, x) in special.iter().enumerate() {
            data.cast::<u32>().add(k).write_volatile(x.to_bits());
        }
        let mut bits = Vec::new();
        for form in 0..FORMS.len() as u32 {
            let p = made(&b, numbers(form, 1, 0));
            b.card.list.SetComputeRootSignature(&b.compute_root);
            b.card.list.SetPipelineState(&p);
            b.card.list.SetComputeRootUnorderedAccessView(3, at);
            b.card.list.Dispatch(4, 1, 1);
            b.card.run();
            bits.push(std::array::from_fn::<u32, 256, _>(|k| data.add(256 + k * 4).cast::<u32>().read_volatile()));
        }
        for (form, name) in FORMS.iter().enumerate() {
            let (mut signs, mut others, mut first) = (0, 0, String::new());
            for (k, (&is, &ours)) in bits[form].iter().zip(&bits[1]).enumerate() {
                let nan = |x: u32| f32::from_bits(x).is_nan();
                if is == ours || nan(is) && nan(ours) {
                    continue;
                }
                if (is | ours) & 0x7FFF_FFFF == 0 { signs += 1 } else { others += 1 }
                if first.len() < 160 {
                    _ = write!(first, " {:e}*{:e}={is:08x}/{ours:08x}", special[k >> 4], special[k & 15]);
                }
            }
            println!("bits of {name:?} against ours, of 256 pairs: {signs} zeros of the other sign, {others} others;{first}");
        }
    }
    let words = [1.01f32, 0.99, 1.02, 0.98, 0.001, -0.001, 0.0005, -0.0005, -0.01, 0.02, -0.03, 0.015, 0.01, -0.02, 0.03, -0.015];
    for sum in 0..2 {
        for (form, name) in FORMS.iter().enumerate() {
            let p = made(&b, numbers(form as u32, 0, sum));
            b.step(&format!("{name}{}", if sum == 1 { ", a sum behind each" } else { "" }), true, 16, |l, k| unsafe {
                if k == 0 {
                    l.SetPipelineState(&p);
                    l.SetComputeRoot32BitConstants(0, 16, words.as_ptr().cast(), 0);
                    l.SetComputeRootUnorderedAccessView(3, at);
                }
                l.Dispatch(8192, 1, 1)
            });
        }
    }
}

/// Reads that wait for each other: each group of 32 threads reads `k[0].z` times where its last read says, one line of 128 bytes
/// for all threads or (`WIDE`) one each, under the mask `k[0].x`.
const CHASE: &str = r#"
cbuffer K : register(b0) { uint4 k[4]; }
RWByteAddressBuffer U : register(u1);
[numthreads(32, 1, 1)] void main(uint3 g : SV_GroupID, uint i : SV_GroupIndex) {
  uint x = (WIDE ? g.x * 32 + i + 1 : g.x + 1) * 2654435761u + k[0].y;
  [loop] for (uint n = 0; n < k[0].z; n++) {
    uint at = WIDE ? x & k[0].x & ~3 : (x & k[0].x & ~127) + i * 4;
    x = (x ^ (U.Load(at) + (x >> 15))) * 1664525u + 1013904223u;
  }
  if (x == 12345) U.Store(0, x);
}
"#;

/// A buffer of `size` bytes (a power of two) on tiles of a heap of its own, `chunk` bytes at a time: in order, or mixed up; the
/// heap's pieces `off` bytes into it.
fn tiled(card: &Card, size: u64, chunk: u64, mixed: bool, off: u64) -> (ID3D12Resource, ID3D12Heap) {
    const TILE: u64 = 65536;
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: size + (4 << 20),
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let (mut heap, mut made): (Option<ID3D12Heap>, Option<ID3D12Resource>) = (None, None);
    let (tiles, n) = ((chunk / TILE) as u32, (size / chunk) as u32);
    // SAFETY: plain creations; arrays of `n` each, whose ranges lie in the buffer and the heap.
    unsafe {
        card.device.CreateHeap(&desc, &mut heap).expect("a heap");
        let of = buffer_desc(size, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        card.device.CreateReservedResource(&of, D3D12_RESOURCE_STATE_COMMON, None, &mut made).expect("a reserved buffer");
        let (heap, made) = (heap.expect("a heap"), made.expect("a buffer"));
        let at: Vec<_> = (0..n).map(|k| D3D12_TILED_RESOURCE_COORDINATE { X: k * tiles, Y: 0, Z: 0, Subresource: 0 }).collect();
        let regions = vec![D3D12_TILE_REGION_SIZE { NumTiles: tiles, UseBox: false.into(), ..Default::default() }; n as usize];
        let place = |k: u32| if mixed { k.wrapping_mul(0x9E37_79B1) & (n - 1) } else { k };
        let from: Vec<u32> = (0..n).map(|k| place(k) * tiles + (off / TILE) as u32).collect();
        let (flags, counts) = (vec![D3D12_TILE_RANGE_FLAG_NONE; n as usize], vec![tiles; n as usize]);
        card.queue.UpdateTileMappings(
            &made,
            n,
            Some(at.as_ptr()),
            Some(regions.as_ptr()),
            &heap,
            n,
            Some(flags.as_ptr()),
            Some(from.as_ptr()),
            Some(counts.as_ptr()),
            D3D12_TILE_MAPPING_FLAG_NONE,
        );
        (made, heap)
    }
}

/// What a read costs that waits for the one before it, in a buffer of its own and in reserved ones as `crate::sparse` maps them;
/// and what a mesh program with such reads costs a draw, by what it declares, by its code and by how many take turns.
#[test]
#[ignore = "a measurement on the card, about 60 s; run by hand (DXC: the compiler)"]
fn c4card_memory_bench() {
    const SIZE: u64 = 1 << 30;
    let mut b = Bench::new();
    let chase = |b: &Bench, wide: u32| -> ID3D12PipelineState {
        let cs = compiled(CHASE, "cs_6_6", &[("WIDE", wide)]);
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer, not released by the description.
            pRootSignature: unsafe { std::mem::transmute_copy(&b.compute_root) },
            CS: code(&cs),
            ..Default::default()
        };
        // SAFETY: live objects.
        unsafe { b.card.device.CreateComputePipelineState(&desc) }.expect("a compute pipeline")
    };
    let programs = [(chase(&b, 0), "one line a read"), (chase(&b, 1), "32 lines a read")];
    let whole = buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, SIZE, true);
    let kinds: Vec<(&str, ID3D12Resource, Option<ID3D12Heap>)> = vec![("a buffer of its own", whole, None)]
        .into_iter()
        .chain(
            [
                ("tiles, in order", SIZE, false, 0),
                ("tiles, 4 MB pieces mixed", 4 << 20, true, 0),
                ("tiles, 4 MB pieces mixed, 64 KB off", 4 << 20, true, 65536),
                ("tiles, 64 KB pieces mixed", 65536, true, 0),
            ]
            .map(|(name, chunk, mixed, off)| {
                let (made, heap) = tiled(&b.card, SIZE, chunk, mixed, off);
                (name, made, Some(heap))
            }),
        )
        .collect();
    const STEPS: u32 = 512;
    for (program, shape) in &programs {
        for groups in [1u32, 680, 4080] {
            for reach in [16u64 << 20, 256 << 20, SIZE] {
                for (name, of, _) in &kinds {
                    // SAFETY: a live buffer.
                    let at = unsafe { of.GetGPUVirtualAddress() };
                    let title = format!("a read of {STEPS}: {shape}, {groups} groups, {} MB: {name}", reach >> 20);
                    b.step(&title, true, STEPS, |l, k| unsafe {
                        // SAFETY: an open list of ours, live objects; every address lies in the buffer.
                        if k == 0 {
                            let words = [(reach - 1) as u32, 7, STEPS];
                            l.SetPipelineState(program);
                            l.SetComputeRoot32BitConstants(0, 3, words.as_ptr().cast(), 0);
                            l.SetComputeRootUnorderedAccessView(3, at);
                            l.Dispatch(groups, 1, 1);
                        }
                    });
                }
            }
        }
    }
    let made = |b: &Bench, declared: u32, said: u32, chain: u32, code: u32, salt: u32| {
        let (sizes, more) = ([("ATTR", 6), ("VERTS", declared), ("PRIMS", declared), ("SAID", said), ("USED", 40)], [("CHAIN", chain), ("CODE", code), ("SALT", salt)]);
        b.mesh(&[&sizes[..], &more[..]].concat())
    };
    // SAFETY: a live buffer.
    let at = unsafe { kinds[0].1.GetGPUVirtualAddress() };
    for (chain, code) in [(16, 0), (0, 900), (16, 900)] {
        for (declared, said) in [(128, 128), (128, 40), (40, 40)] {
            let many = if (declared, said) == (128, 40) { 1 } else { 32 };
            let p: Vec<_> = (0..many).map(|k| made(&b, declared, said, chain, code, k * 2 + 1)).collect();
            for turns in [1u32, 8, 32].into_iter().filter(|&n| n <= many) {
                for (draws, groups) in [(1u32, 1u32), (4096, 1), (4096, 2)] {
                    let title = format!("mesh: {chain} reads, {} instructions more, {declared} declared, {said} told, {turns} pipelines, {groups} groups a draw", code * 2);
                    b.step(&title, false, draws, |l, k| unsafe {
                        // SAFETY: an open list of ours, live objects; every address lies in the buffer.
                        if k == 0 {
                            let mask = (SIZE - 1) as u32;
                            l.SetGraphicsRoot32BitConstants(0, 1, (&raw const mask).cast(), 12);
                            l.SetGraphicsRootShaderResourceView(3, at);
                        }
                        if k == 0 || turns > 1 {
                            l.SetPipelineState(&p[(k % turns) as usize]);
                        }
                        l.SetGraphicsRoot32BitConstants(0, 1, (&raw const k).cast(), 0);
                        l.DispatchMesh(groups, 1, 1)
                    });
                }
            }
        }
    }
}

/// [`MESH`]'s work as a vertex program: 128 vertices an instance, of the instance's own chain of reads.
const VERTEX: &str = r#"
cbuffer K : register(b0) { uint4 k[4]; }
cbuffer A : register(b1) { float4 a[16]; }
ByteAddressBuffer T : register(t1);
struct V { float4 p : SV_Position; float4 x[ATTR] : X; };
V main(uint i : SV_VertexID) {
  uint x = (k[0].x * 64 + 1) * 2654435761u;
  [loop] for (uint c = 0; c < CHAIN; c++) x = (x ^ (T.Load((x & k[3].x & ~1023) + i * 8) + (x >> 15))) * 1664525u + 1013904223u;
  [unroll] for (uint d = 0; d < CODE; d++) x = (x ^ (d * 0x9E3779B9u + SALT)) * 2654435761u;
  V o;
  float2 at = float2(((k[0].x * 11) & 255) + ((i * 37) & 3), ((k[0].x * 23) & 255) + ((i * 91) & 3)) / 128.0 - 1.0;
  o.p = float4(at + a[i & 15].xy * 0.001, x == 12345 ? 0.25 : 0.5, 1);
  for (uint n = 0; n < ATTR; n++) o.x[n] = a[(i + n) & 15];
  return o;
}
"#;

/// Which change between two draws keeps the card from working on many of them at once: the same work each time (16 reads that wait
/// for each other, 1,800 instructions, 128 vertices), and one thing that is not the same.
#[test]
#[ignore = "a measurement on the card, about 60 s; run by hand (DXC: the compiler)"]
fn c4card_switch_bench() {
    const MANY: u32 = 8;
    const DRAWS: u32 = 4096;
    let mut b = Bench::new();
    let ms: Vec<_> = (0..MANY)
        .map(|k| {
            let sizes = [("ATTR", 6), ("VERTS", 128), ("PRIMS", 128), ("SAID", 128), ("USED", 40), ("CHAIN", 16), ("CODE", 900), ("SALT", k * 2 + 1)];
            compiled(MESH, "ms_6_6", &sizes)
        })
        .collect();
    let ps: Vec<_> = (0..MANY).map(|k| compiled(PIXEL, "ps_6_6", &[("ATTR", 6), ("TINT", k)])).collect();
    let all = |f: &dyn Fn(usize) -> ID3D12PipelineState| (0..MANY as usize).map(f).collect::<Vec<_>>();
    let kinds = [
        ("the same pipeline set again", vec![b.mesh_of(&ms[0], &ps[0], 0); MANY as usize]),
        ("pipelines alike", all(&|_| b.mesh_of(&ms[0], &ps[0], 0))),
        ("the depth bias", all(&|k| b.mesh_of(&ms[0], &ps[0], k as i32))),
        ("the pixel program", all(&|k| b.mesh_of(&ms[0], &ps[k], 0))),
        ("the mesh program", all(&|k| b.mesh_of(&ms[k], &ps[0], 0))),
        ("both programs", all(&|k| b.mesh_of(&ms[k], &ps[k], 0))),
        ("the mesh program, no pixel program", all(&|k| b.mesh_of(&ms[k], &[], 0))),
    ];
    let data = buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, 1 << 28, true);
    // SAFETY: a live buffer.
    let at = unsafe { data.GetGPUVirtualAddress() };
    // SAFETY (all steps): an open list of ours, live objects; every address lies in the buffer.
    let start = |l: &ID3D12GraphicsCommandList6, k: u32| unsafe {
        if k == 0 {
            let mask = (1u32 << 28) - 1;
            l.SetGraphicsRoot32BitConstants(0, 1, (&raw const mask).cast(), 12);
            l.SetGraphicsRootShaderResourceView(3, at);
        }
        l.SetGraphicsRoot32BitConstants(0, 1, (&raw const k).cast(), 0);
    };
    b.step("one draw", false, 1, |l, k| unsafe { start(l, k); l.SetPipelineState(&kinds[0].1[0]); l.DispatchMesh(1, 1, 1) });
    for (name, p) in &kinds {
        for run in [1, 2, 4, 16] {
            b.step(&format!("changes every {run} draws: {name}"), false, DRAWS, |l, k| unsafe {
                start(l, k);
                if k % run == 0 {
                    l.SetPipelineState(&p[(k / run % MANY) as usize]);
                }
                l.DispatchMesh(1, 1, 1)
            });
        }
    }
    let both = &kinds[5].1;
    for (groups, draws) in [(2u32, DRAWS), (8, DRAWS / 2), (32, DRAWS / 8)] {
        for (name, many) in [("one pipeline", 1), ("both programs", MANY)] {
            b.step(&format!("{groups} groups a draw, changes every draw: {name}"), false, draws, |l, k| unsafe {
                start(l, k);
                l.SetPipelineState(&both[(k % many) as usize]);
                l.DispatchMesh(groups, 1, 1)
            });
        }
    }
    let one = &kinds[0].1[0];
    let target = b.target;
    b.step("changes every draw: the viewport", false, DRAWS, |l, k| unsafe {
        start(l, k);
        if k == 0 {
            l.SetPipelineState(one);
        }
        l.RSSetViewports(&[D3D12_VIEWPORT { Width: 256.0 - (k % 8) as f32, Height: 256.0, MaxDepth: 1.0, ..Default::default() }]);
        l.DispatchMesh(1, 1, 1)
    });
    b.step("changes every draw: a target bound or none", false, DRAWS, |l, k| unsafe {
        start(l, k);
        if k == 0 {
            l.SetPipelineState(one);
        }
        l.OMSetRenderTargets(k % 2, (k % 2 == 1).then_some(&raw const target), false, None);
        l.DispatchMesh(1, 1, 1)
    });
    b.step("changes every draw: the stencil's number and the blend factor", false, DRAWS, |l, k| unsafe {
        start(l, k);
        if k == 0 {
            l.SetPipelineState(one);
        }
        l.OMSetStencilRef(k % 8);
        l.OMSetBlendFactor(Some(&[(k % 8) as f32 / 8.0; 4]));
        l.DispatchMesh(1, 1, 1)
    });
    let vs: Vec<_> = (0..MANY)
        .map(|k| {
            let vs = compiled(VERTEX, "vs_6_6", &[("ATTR", 6), ("CHAIN", 16), ("CODE", 900), ("SALT", k * 2 + 1)]);
            b.vertex_of(&vs, &ps[k as usize])
        })
        .collect();
    let vertices = |l: &ID3D12GraphicsCommandList6, k: u32, of: &ID3D12PipelineState| unsafe {
        start(l, k);
        if k == 0 {
            l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
        l.SetPipelineState(of);
        l.DrawInstanced(120, 1, 0, 0)
    };
    b.step("one vertex draw", false, 1, |l, k| vertices(l, k, &vs[0]));
    b.step("vertex draws: one pipeline", false, DRAWS, |l, k| vertices(l, k, &vs[0]));
    for run in [1, 4, 16] {
        b.step(&format!("vertex draws, changes every {run} draws: both programs"), false, DRAWS, |l, k| vertices(l, k, &vs[(k / run % MANY) as usize]));
    }
    b.step("mesh and vertex draws by turns, one pipeline each", false, DRAWS, |l, k| {
        if k % 2 == 0 {
            vertices(l, k, &vs[0]);
        } else {
            start(l, k);
            // SAFETY: as above.
            unsafe {
                l.SetPipelineState(one);
                l.DispatchMesh(1, 1, 1);
            }
        }
    });
}

/// What the cost of a pipeline change goes by: how long the draws live, how many pipelines there are, what a mesh program puts out,
/// how the draw is asked for; and the same for vertex programs and dispatches.
#[test]
#[ignore = "a measurement on the card, about 30 s; run by hand (DXC: the compiler)"]
fn c4card_change_bench() {
    const DRAWS: u32 = 3072;
    let mut b = Bench::new();
    let data = buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, 1 << 28, true);
    // SAFETY: a live buffer.
    let at = unsafe { data.GetGPUVirtualAddress() };
    // SAFETY (all steps): an open list of ours, live objects; every address lies in the buffer.
    let start = |l: &ID3D12GraphicsCommandList6, k: u32| unsafe {
        if k == 0 {
            let mask = (1u32 << 28) - 1;
            l.SetGraphicsRoot32BitConstants(0, 1, (&raw const mask).cast(), 12);
            l.SetGraphicsRootShaderResourceView(3, at);
            l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
        l.SetGraphicsRoot32BitConstants(0, 1, (&raw const k).cast(), 0);
    };
    let mesh = |l: &ID3D12GraphicsCommandList6, k: u32, p: &[ID3D12PipelineState], run: u32| unsafe {
        start(l, k);
        if k % run == 0 {
            l.SetPipelineState(&p[(k / run) as usize % p.len()]);
        }
        l.DispatchMesh(1, 1, 1)
    };
    let vertex = |l: &ID3D12GraphicsCommandList6, k: u32, p: &[ID3D12PipelineState], run: u32| unsafe {
        start(l, k);
        if k % run == 0 {
            l.SetPipelineState(&p[(k / run) as usize % p.len()]);
        }
        l.DrawInstanced(120, 1, 0, 0)
    };
    let ps = compiled(PIXEL, "ps_6_6", &[("ATTR", 6)]);
    let of = |attributes: u32, declared: u32, threads: u32, (chain, code): (u32, u32), mark: u32| {
        let sizes = [("ATTR", attributes), ("VERTS", declared), ("PRIMS", declared), ("SAID", declared), ("USED", declared.min(40)), ("THREADS", threads)];
        compiled(MESH, "ms_6_6", &[&sizes[..], &[("CHAIN", chain), ("CODE", code), ("MARK", mark)][..]].concat())
    };
    let long = (16u32, 900u32);
    for work in [(0, 0), (4, 0), long, (48, 900)] {
        let title = format!("mesh, {} reads and {} instructions", work.0, work.1 * 2);
        let programs: Vec<_> = (0..8).map(|k| b.mesh_of(&of(6, 128, 128, work, k * 2 + 1), &ps, 0)).collect();
        let same = of(6, 128, 128, work, 1);
        let alike: Vec<_> = (0..2).map(|_| b.mesh_of(&same, &ps, 0)).collect();
        b.step(&format!("{title}: one draw"), false, 1, |l, k| mesh(l, k, &programs[..1], 1));
        b.step(&format!("{title}: one pipeline"), false, DRAWS, |l, k| mesh(l, k, &programs[..1], 1));
        b.step(&format!("{title}: a pipeline and its twin, every draw"), false, DRAWS, |l, k| mesh(l, k, &alike, 1));
        for run in [1, 3, 12] {
            b.step(&format!("{title}: 8 programs, every {run} draws"), false, DRAWS, |l, k| mesh(l, k, &programs, run));
        }
    }
    let same = of(6, 128, 128, long, 1);
    let alike: Vec<_> = (0..64).map(|_| b.mesh_of(&same, &ps, 0)).collect();
    for many in [2, 3, 4, 8, 16, 64] {
        b.step(&format!("{many} pipelines alike, every draw"), false, DRAWS, |l, k| mesh(l, k, &alike[..many], 1));
    }
    b.step("another pipeline set and the first again before each draw", false, DRAWS, |l, k| unsafe {
        start(l, k);
        l.SetPipelineState(&alike[1]);
        l.SetPipelineState(&alike[0]);
        l.DispatchMesh(1, 1, 1)
    });
    for (name, attributes, declared, threads) in [("1 attribute", 1, 128, 128), ("12 attributes", 12, 128, 128), ("40 vertices declared", 6, 40, 128), ("32 threads, 32 vertices", 6, 32, 32)] {
        let (ms, ps) = (of(attributes, declared, threads, long, 1), compiled(PIXEL, "ps_6_6", &[("ATTR", attributes)]));
        let p: Vec<_> = (0..8).map(|_| b.mesh_of(&ms, &ps, 0)).collect();
        b.step(&format!("{name}: one draw"), false, 1, |l, k| mesh(l, k, &p[..1], 1));
        b.step(&format!("{name}: one pipeline"), false, DRAWS, |l, k| mesh(l, k, &p[..1], 1));
        b.step(&format!("{name}: 8 pipelines alike, every draw"), false, DRAWS, |l, k| mesh(l, k, &p, 1));
    }
    let signature = b.signature(D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH_MESH);
    let one = records(&mut b, D3D12_HEAP_TYPE_DEFAULT, 1);
    for (name, many, run) in [("one pipeline", 1, 1), ("8 pipelines alike, every draw", 8, 1), ("8 pipelines alike, every 3 draws", 8, 3)] {
        b.step(&format!("indirect: {name}"), false, DRAWS, |l, k| unsafe {
            start(l, k);
            if k % run == 0 {
                l.SetPipelineState(&alike[(k / run) as usize % many]);
            }
            l.ExecuteIndirect(&signature, 1, &one, u64::from(k) * 12, None, 0)
        });
    }
    for work in [long, (48, 900)] {
        let title = format!("vertex, {} reads and {} instructions", work.0, work.1 * 2);
        let vs = |k: u32| compiled(VERTEX, "vs_6_6", &[("ATTR", 6), ("CHAIN", work.0), ("CODE", work.1), ("SALT", k * 2 + 1)]);
        let programs: Vec<_> = (0..8).map(|k| b.vertex_of(&vs(k), &ps)).collect();
        let same = vs(0);
        let alike: Vec<_> = (0..8).map(|_| b.vertex_of(&same, &ps)).collect();
        b.step(&format!("{title}: one draw"), false, 1, |l, k| vertex(l, k, &programs[..1], 1));
        b.step(&format!("{title}: one pipeline"), false, DRAWS, |l, k| vertex(l, k, &programs[..1], 1));
        b.step(&format!("{title}: a pipeline and its twin, every draw"), false, DRAWS, |l, k| vertex(l, k, &alike[..2], 1));
        b.step(&format!("{title}: 8 pipelines alike, every draw"), false, DRAWS, |l, k| vertex(l, k, &alike, 1));
        for run in [1, 3] {
            b.step(&format!("{title}: 8 programs, every {run} draws"), false, DRAWS, |l, k| vertex(l, k, &programs, run));
        }
    }
    let cs = compiled(CHASE, "cs_6_6", &[("WIDE", 0)]);
    let compute: Vec<ID3D12PipelineState> = (0..8)
        .map(|_| {
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer, not released by the description.
                pRootSignature: unsafe { std::mem::transmute_copy(&b.compute_root) },
                CS: code(&cs),
                ..Default::default()
            };
            // SAFETY: live objects.
            unsafe { b.card.device.CreateComputePipelineState(&desc) }.expect("a compute pipeline")
        })
        .collect();
    let dispatch = |l: &ID3D12GraphicsCommandList6, k: u32, many: usize, run: u32| unsafe {
        if k == 0 {
            let words = [(1u32 << 28) - 1, 7, 32];
            l.SetComputeRoot32BitConstants(0, 3, words.as_ptr().cast(), 0);
            l.SetComputeRootUnorderedAccessView(3, at);
        }
        if k % run == 0 {
            l.SetPipelineState(&compute[(k / run) as usize % many]);
        }
        l.Dispatch(1, 1, 1)
    };
    b.step("one dispatch, 32 reads", true, 1, |l, k| dispatch(l, k, 1, 1));
    b.step("dispatches: one pipeline", true, DRAWS, |l, k| dispatch(l, k, 1, 1));
    b.step("dispatches: 8 pipelines alike, every one", true, DRAWS, |l, k| dispatch(l, k, 8, 1));
    b.step("dispatches: 8 pipelines alike, every 3", true, DRAWS, |l, k| dispatch(l, k, 8, 3));
}

/// `CHAIN` steps of one read and `WORK` instructions, each step where a bit says so: read from memory and always set, which no compiler
/// can know. `FORM` 0: without asking; 1: a branch round each step; 2: every step worked out and then chosen. `APART`: no step's address needs the
/// last step's value. `WIDE` 4: a thread does four vertices at once; `PASSES`: one after another.
const BRANCH: &str = r#"
cbuffer K : register(b0) { uint4 k[4]; }
cbuffer A : register(b1) { float4 a[16]; }
ByteAddressBuffer T : register(t1);
struct V { float4 p : SV_Position; float4 x[6] : X; };
struct P { bool cull : SV_CullPrimitive; };
#if WIDE == 4
#define U uint4
U load(U at) { return uint4(T.Load(at.x), T.Load(at.y), T.Load(at.z), T.Load(at.w)); }
#else
#define U uint
U load(U at) { return T.Load(at); }
#endif
U stepped(U x, U i, uint c, uint g) {
#if APART
  uint from = (g + k[0].x * 64 + c * 977 + 1) * 2654435761u;
  U y = x ^ load((from & k[3].x & ~1023) + i * 8);
#else
  U y = (x ^ (load((x & k[3].x & ~1023) + i * 8) + (x >> 15))) * 1664525u + SALT;
#endif
  [unroll] for (uint n = 0; n < WORK / 3; n++) y = (y ^ (y >> 7)) * (2654435761u + n * 2);
  return y;
}
U work(U i, uint g) {
  U x = (g + k[0].x * 64 + SALT) * 2654435761u;
  U bits = ~load(i * 4);
  [unroll] for (uint c = 0; c < CHAIN; c++) {
    U on = bits & (1u << (c & 31));
#if FORM == 0
    x = stepped(x, i, c, g);
#elif FORM == 1 && WIDE == 4
    [branch] if (any(on != 0)) x = select(on != 0, stepped(x, i, c, g), x);
#elif FORM == 1
    [branch] if (on != 0) x = stepped(x, i, c, g);
#else
    x = select(on != 0, stepped(x, i, c, g), x);
#endif
  }
  return x + bits;
}
V made(uint i, uint x, uint g) {
  float2 at = float2(((g * 11 + k[0].x) & 255) + ((i * 37) & 3), ((g * 23 + k[0].x * 5) & 255) + ((i * 91) & 3)) / 128.0 - 1.0;
  V o;
  o.p = float4(at + a[i & 15].xy * 0.001, x == 12345 ? 0.25 : 0.5, 1);
  [unroll] for (uint n = 0; n < 6; n++) o.x[n] = a[(i + n) & 15] + float(x >> 28);
  return o;
}
#ifdef VERTEX
V main(uint i : SV_VertexID) { return made(i & 127, work(i & 127, 0), 0); }
#else
[numthreads(THREADS, 1, 1)] [outputtopology("triangle")]
void main(uint3 g : SV_GroupID, uint i : SV_GroupIndex, out vertices V v[SAID], out indices uint3 t[SAID], out primitives P q[SAID]) {
  SetMeshOutputCounts(SAID, SAID);
#if WIDE == 4
  uint4 ids = i + uint4(0, 32, 64, 96);
  uint4 x = work(ids, g.x);
  [unroll] for (uint n = 0; n < 4; n++) {
    v[ids[n]] = made(ids[n], x[n], g.x);
    t[ids[n]] = uint3(ids[n], (ids[n] + 1) % 40, (ids[n] + 2) % 40);
    q[ids[n]].cull = ids[n] >= 40;
  }
#else
  [loop] for (uint r = 0; r < PASSES; r++) {
    uint n = i + r * THREADS;
    v[n] = made(n, work(n, g.x), g.x);
    t[n] = uint3(n, (n + 1) % 40, (n + 2) % 40);
    q[n].cull = n >= 40;
  }
#endif
}
#endif
"#;

/// Whether a group of 128 threads, which the card starts as one wave of 32, does its vertices one after another where the program branches, as
/// the title's do some 340 times: the same reads and work with branches, without them, chosen afterwards, and four vertices to a thread.
#[test]
#[ignore = "a measurement on the card, about 60 s; run by hand (DXC: the compiler)"]
fn c4card_branch_bench() {
    const DRAWS: u32 = 3072;
    let mut b = Bench::new();
    let data = buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, 1 << 25, true);
    // SAFETY: a live buffer.
    let at = unsafe { data.GetGPUVirtualAddress() };
    let ps = compiled(PIXEL, "ps_6_6", &[("ATTR", 6)]);
    // SAFETY (all steps): an open list of ours, live objects; every address lies in the buffer (zeros, which make every bit asked for set).
    let draw = |l: &ID3D12GraphicsCommandList6, k: u32, p: &[ID3D12PipelineState], run: u32, vertices: u32| unsafe {
        if k == 0 {
            let mask = (1u32 << 25) - 1;
            l.SetGraphicsRoot32BitConstants(0, 1, (&raw const mask).cast(), 12);
            l.SetGraphicsRootShaderResourceView(3, at);
            l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
        l.SetGraphicsRoot32BitConstants(0, 1, (&raw const k).cast(), 0);
        if k % run == 0 {
            l.SetPipelineState(&p[(k / run) as usize % p.len()]);
        }
        if vertices == 0 { l.DispatchMesh(1, 1, 1) } else { l.DrawInstanced(vertices, 1, 0, 0) }
    };
    // Its name; branches (FORM), steps apart, threads, vertices to a thread at once, one after another, vertices of a vertex program.
    let forms: [(&str, u32, u32, u32, u32, u32, u32); 14] = [
        ("128 threads, no branch", 0, 0, 128, 1, 1, 0),
        ("128 threads, branches", 1, 0, 128, 1, 1, 0),
        ("128 threads, chosen", 2, 0, 128, 1, 1, 0),
        ("32 threads of 4 at once, branches", 1, 0, 32, 4, 1, 0),
        ("32 threads, 4 one after another, branches", 1, 0, 32, 1, 4, 0),
        ("32 threads, 32 vertices, branches", 1, 0, 32, 1, 1, 0),
        ("steps apart: 128 threads, no branch", 0, 1, 128, 1, 1, 0),
        ("steps apart: 128 threads, branches", 1, 1, 128, 1, 1, 0),
        ("steps apart: 128 threads, chosen", 2, 1, 128, 1, 1, 0),
        ("steps apart: 32 threads of 4 at once, branches", 1, 1, 32, 4, 1, 0),
        ("steps apart: 32 threads, 32 vertices, branches", 1, 1, 32, 1, 1, 0),
        ("vertex program, 120 vertices, branches", 1, 0, 0, 1, 1, 120),
        ("vertex program, 384 vertices, branches", 1, 0, 0, 1, 1, 384),
        ("steps apart: vertex program, 384 vertices, branches", 1, 1, 0, 1, 1, 384),
    ];
    for (name, form, apart, threads, wide, passes, vertices) in forms {
        let made: Vec<_> = (0..8u32)
            .map(|k| {
                let mut sizes = vec![("FORM", form), ("APART", apart), ("WIDE", wide), ("PASSES", passes), ("CHAIN", 48), ("WORK", 24), ("SALT", k * 2 + 1)];
                if vertices == 0 {
                    sizes.extend([("THREADS", threads), ("SAID", threads * wide * passes)]);
                    b.mesh_of(&compiled(BRANCH, "ms_6_6", &sizes), &ps, 0)
                } else {
                    sizes.push(("VERTEX", 1));
                    b.vertex_of(&compiled(BRANCH, "vs_6_6", &sizes), &ps)
                }
            })
            .collect();
        b.step(&format!("{name}: one draw"), false, 1, |l, k| draw(l, k, &made[..1], 1, vertices));
        b.step(&format!("{name}: one pipeline"), false, DRAWS, |l, k| draw(l, k, &made[..1], 1, vertices));
        b.step(&format!("{name}: 8 programs, every 3 draws"), false, DRAWS, |l, k| draw(l, k, &made, 3, vertices));
    }
}

/// A group as the title's: a thread makes the primitive of its number with a few reads, then the vertex of its number with many, each behind a
/// branch no compiler can know ([`BRANCH`]). `VERTEX`: the same as a vertex program: a triangle's corner does the primitive's part for the
/// triangle, then the vertex' part for the vertex it names; no triangle past `PRIMS`.
const RECORD: &str = r#"
cbuffer K : register(b0) { uint4 k[4]; }
cbuffer A : register(b1) { float4 a[16]; }
ByteAddressBuffer T : register(t1);
struct V { float4 p : SV_Position; float4 x[6] : X; };
uint work(uint i, uint g, uint from, uint to) {
  uint x = (g + k[0].x * 64 + SALT) * 2654435761u;
  uint bits = ~T.Load(i * 4);
  [unroll] for (uint c = from; c < to; c++) {
    [branch] if (bits & (1u << (c & 31))) {
      x = (x ^ (T.Load((x & k[3].x & ~1023) + i * 8) + (x >> 15))) * 1664525u + SALT;
      [unroll] for (uint n = 0; n < 8; n++) x = (x ^ (x >> 7)) * (2654435761u + n * 2);
    }
  }
  return x + bits;
}
uint3 corners(uint p, uint g) { uint x = work(p, g, 0, 6) >> 31; return uint3(p % 64, (p + 1 + x) % 64, (p + 9) % 64); }
V made(uint i, uint g) {
  uint x = work(i, g, 6, 48);
  float2 at = float2(((g * 11 + k[0].x) & 255) + ((i * 37) & 3), ((g * 23 + k[0].x * 5) & 255) + ((i * 91) & 3)) / 128.0 - 1.0;
  V o;
  o.p = float4(at + a[i & 15].xy * 0.001, x == 12345 ? 0.25 : 0.5, 1);
  [unroll] for (uint n = 0; n < 6; n++) o.x[n] = a[(i + n) & 15] + float(x >> 28);
  return o;
}
#ifdef VERTEX
V main(uint v : SV_VertexID, uint g : GROUP) {
  uint p = v / 3;
  [branch] if (p >= PRIMS + T.Load(0)) { V none = (V)0; none.p = float4(2, 2, 2, 1); return none; }
  uint3 t = corners(p, g);
  return made(v % 3 == 0 ? t.x : v % 3 == 1 ? t.y : t.z, g);
}
#else
[numthreads(128, 1, 1)] [outputtopology("triangle")]
void main(uint3 g : SV_GroupID, uint i : SV_GroupIndex, out vertices V v[128], out indices uint3 t[128]) {
  SetMeshOutputCounts(128, 128);
  t[i] = 0;
  if (i < PRIMS + T.Load(0)) t[i] = corners(i, g.x);
  v[i] = made(i, g.x);
}
#endif
"#;

/// The title's mesh draws take their number of groups from a record `{x, 1, 1, 0}` its culling wrote. The same work as mesh groups and as
/// vertex programs: started directly; from records turned into a draw's; and from the title's own, read as the count of a table of draws
/// of one group each, whose number a vertex stream gives.
#[test]
#[ignore = "a measurement on the card, about 60 s; run by hand (DXC: the compiler)"]
fn c4card_record_bench() {
    const GROUPS: u32 = 3072;
    const TABLE: u32 = 65536;
    let mut b = Bench::new();
    let data = buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, 1 << 25, true);
    // SAFETY: a live buffer.
    let at = unsafe { data.GetGPUVirtualAddress() };
    let ps = compiled(PIXEL, "ps_6_6", &[("ATTR", 6)]);
    let filled = |b: &mut Bench, words: &[u32]| {
        let size = words.len() as u64 * 4;
        let (from, to) = (buffer(&b.card, D3D12_HEAP_TYPE_UPLOAD, size, false), buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, size, false));
        // SAFETY: the open list, two live buffers of one size; run and waited for before `from` goes.
        unsafe {
            let mut into = std::ptr::null_mut();
            from.Map(0, None, Some(&mut into)).expect("mapped");
            std::ptr::copy_nonoverlapping(words.as_ptr(), into.cast::<u32>(), words.len());
            from.Unmap(0, None);
            b.card.list.CopyBufferRegion(&to, 0, &from, 0, size);
        }
        b.card.run();
        to
    };
    let table = filled(&mut b, &(0..TABLE).flat_map(|g| [384, 1, 0, g]).collect::<Vec<_>>());
    let numbers = filled(&mut b, &(0..TABLE).collect::<Vec<_>>());
    // SAFETY: a live buffer.
    let stream = D3D12_VERTEX_BUFFER_VIEW { BufferLocation: unsafe { numbers.GetGPUVirtualAddress() }, SizeInBytes: TABLE * 4, StrideInBytes: 4 };
    let (mesh, vertex) = (b.signature_of(D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH_MESH, 16), b.signature_of(D3D12_INDIRECT_ARGUMENT_TYPE_DRAW, 16));
    for prims in [120, 60] {
        let with = |k: u32| [("PRIMS", prims), ("SALT", k * 2 + 1), ("VERTEX", 1)];
        let meshes: Vec<_> = (0..8).map(|k| b.mesh_of(&compiled(RECORD, "ms_6_6", &with(k)[..2]), &ps, 0)).collect();
        let vertices: Vec<_> = (0..8).map(|k| b.grouped_of(&compiled(RECORD, "vs_6_6", &with(k)), &ps)).collect();
        for x in [1u32, 4, 16, 64] {
            let draws = GROUPS / x;
            let title = filled(&mut b, &(0..draws).flat_map(|_| [x, 1, 1, 0]).collect::<Vec<_>>());
            let turned = filled(&mut b, &(0..draws).flat_map(|_| [384, x, 0, 0]).collect::<Vec<_>>());
            for (many, run) in [(1usize, 1u32), (8, 3)] {
                // SAFETY (all steps): an open list of ours, live objects; every address lies in its buffer.
                let begin = |l: &ID3D12GraphicsCommandList6, k: u32, p: &[ID3D12PipelineState]| unsafe {
                    if k == 0 {
                        let mask = (1u32 << 25) - 1;
                        l.SetGraphicsRoot32BitConstants(0, 1, (&raw const mask).cast(), 12);
                        l.SetGraphicsRootShaderResourceView(3, at);
                        l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                        l.IASetVertexBuffers(0, Some(&[stream]));
                    }
                    l.SetGraphicsRoot32BitConstants(0, 1, (&raw const k).cast(), 0);
                    if k % run == 0 {
                        l.SetPipelineState(&p[(k / run) as usize % many]);
                    }
                };
                let what = format!("{prims} triangles, {x} groups a draw, {}", if many == 1 { "one pipeline" } else { "8 programs, every 3 draws" });
                let from = |k: u32| u64::from(k) * 16;
                let forms: [(&str, &dyn Fn(&ID3D12GraphicsCommandList6, u32)); 5] = [
                    ("mesh, the title's record", &|l, k| unsafe { begin(l, k, &meshes); l.ExecuteIndirect(&mesh, 1, &title, from(k), None, 0) }),
                    ("vertex, direct", &|l, k| unsafe { begin(l, k, &vertices); l.DrawInstanced(384, x, 0, 0) }),
                    ("vertex, a draw's record", &|l, k| unsafe { begin(l, k, &vertices); l.ExecuteIndirect(&vertex, 1, &turned, from(k), None, 0) }),
                    ("vertex, the title's record as a count of 65,536", &|l, k| unsafe {
                        begin(l, k, &vertices);
                        l.ExecuteIndirect(&vertex, TABLE, &table, 0, &title, from(k))
                    }),
                    ("vertex, the title's record as a count of 256", &|l, k| unsafe {
                        begin(l, k, &vertices);
                        l.ExecuteIndirect(&vertex, 256, &table, 0, &title, from(k))
                    }),
                ];
                for (name, form) in forms {
                    if many == 1 {
                        let [started, triangles] = b.started(draws, form);
                        println!("           started {started} vertices, {triangles} triangles: {name}");
                        if name.starts_with("vertex") {
                            assert_eq!(started, u64::from(GROUPS) * 384, "{what}: {name}");
                        }
                    }
                    b.step(&format!("{what}: {name}"), false, draws, form);
                }
            }
        }
    }
}
