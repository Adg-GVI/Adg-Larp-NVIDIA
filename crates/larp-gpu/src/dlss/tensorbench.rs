// C3DLAA. SPDX-License-Identifier: GPL-3.0-or-later
//! What DLAA and DLSS cost the card at the user's output, by themselves, and whether they run on its tensor cores
//! (docs/topics/dlaa.md). A measurement, run by hand:
//! `cargo test -p larp-gpu --lib -- --ignored dlaa_on_the_tensor_cores --nocapture --test-threads 1`, under Nsight Systems'
//! counter sampling to see the tensor cores (`probes\tensor.py`): the driver tells no program of a GeForce card about them.
//! Each step runs for [`LONG`], then the card rests; two of them have no network in them (nothing at all, an ordinary
//! program), and the tensor cores must stand still there or the counter does not count what it says.
//! With `LARP_TENSOR_OUT=<file>` a line a step: its begin and end in ns since 1970, ms a run, its name.

use std::fmt::Write as _;
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::*;

const LONG: Duration = Duration::from_millis(1500);
const REST: Duration = Duration::from_millis(500);
/// Runs in one list.
const RUNS: u32 = 4;
const OUTPUT: [u32; 2] = [3440, 1440];
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

/// An ordinary program: products and sums of 32-bit floats, no matrices.
const ORDINARY: &str = r#"
RWByteAddressBuffer U : register(u1);
[numthreads(64, 1, 1)] void main(uint3 i : SV_DispatchThreadID) {
  float4 x = float4(i.x, i.x + 1, i.x + 2, i.x + 3) * 0.0001;
  [loop] for (uint n = 0; n < 4096; n++) x = mad(x.yzwx, 0.9998, x * 0.0001 + 0.5);
  U.Store((i.x & 4095) * 4, asuint(dot(x, 1)));
}
"#;

struct Bench {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    sent: u64,
    queries: ID3D12QueryHeap,
    times: ID3D12Resource,
    hz: f64,
    out: String,
}

impl Bench {
    fn new(device: &ID3D12Device) -> Bench {
        // SAFETY: plain creations on the host's device.
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .expect("a queue");
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("an allocator");
            let list = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).expect("a list");
            let mut queries: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut queries)
                .expect("queries");
            let hz = queue.GetTimestampFrequency().expect("a clock") as f64;
            let times = buffer(device, 16, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_FLAG_NONE);
            let fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
            Bench { device: device.clone(), queue, allocator, list, fence, sent: 0, queries: queries.expect("queries"), times, hz, out: String::new() }
        }
    }

    /// The list runs, and is open again once it has.
    fn submit(&mut self) {
        // SAFETY: the bench's own list, closed before it runs and waited for.
        unsafe {
            self.list.Close().expect("the list closes");
            self.queue.ExecuteCommandLists(&[Some(self.list.cast::<ID3D12CommandList>().expect("a command list"))]);
            self.sent += 1;
            self.queue.Signal(&self.fence, self.sent).expect("a signal");
            let began = Instant::now();
            while self.fence.GetCompletedValue() < self.sent {
                assert!(began.elapsed().as_secs() < 30, "the card did not finish in 30 s");
                std::thread::yield_now();
            }
            self.device.GetDeviceRemovedReason().expect("the device is there");
            self.allocator.Reset().expect("the allocator resets");
            self.list.Reset(&self.allocator, None).expect("the list resets");
        }
    }

    fn texture(&self, size: [u32; 2], format: DXGI_FORMAT, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size[0]),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        made(&self.device, &desc, D3D12_HEAP_TYPE_DEFAULT, state)
    }

    /// Runs what `record` records, [`RUNS`] of it a list, over and over for [`LONG`]; the median of a run's ms on the card.
    fn step(&mut self, name: &str, mut record: impl FnMut(&ID3D12GraphicsCommandList, u32)) -> f64 {
        let since = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).expect("after 1970").as_nanos();
        // (What is made or compiled at the first run is not the step's.)
        record(&self.list, 0);
        self.submit();
        std::thread::sleep(REST);
        let (begin, began, mut took, mut n) = (SystemTime::now(), Instant::now(), Vec::new(), 1);
        while began.elapsed() < LONG {
            // SAFETY: an open list of ours and its two times, read once it has run.
            unsafe {
                self.list.EndQuery(&self.queries, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                for _ in 0..RUNS {
                    record(&self.list, n);
                    n += 1;
                }
                self.list.EndQuery(&self.queries, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                self.list.ResolveQueryData(&self.queries, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &self.times, 0);
                self.submit();
                let mut at = std::ptr::null_mut();
                self.times.Map(0, None, Some(&mut at)).expect("the times map");
                let [a, b] = at.cast::<[u64; 2]>().read_volatile();
                self.times.Unmap(0, None);
                took.push((b - a) as f64 * 1e3 / self.hz / f64::from(RUNS));
            }
        }
        let end = SystemTime::now();
        took.sort_by(f64::total_cmp);
        let each = took[took.len() / 2];
        println!("{each:8.3} ms  {name}  ({} runs)", took.len() * RUNS as usize);
        _ = writeln!(self.out, "{} {} {each:.4} {name}", since(begin), since(end));
        std::thread::sleep(REST);
        each
    }

    /// The card with nothing of ours on it.
    fn nothing(&mut self) {
        let since = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).expect("after 1970").as_nanos();
        let begin = SystemTime::now();
        std::thread::sleep(LONG);
        _ = writeln!(self.out, "{} {} 0 control: nothing", since(begin), since(SystemTime::now()));
    }
}

fn made(device: &ID3D12Device, desc: &D3D12_RESOURCE_DESC, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made) }.expect("a resource");
    made.expect("a resource")
}

fn buffer(device: &ID3D12Device, bytes: u64, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES, flags: D3D12_RESOURCE_FLAGS) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    made(device, &desc, kind, state)
}

fn written(list: &ID3D12GraphicsCommandList, resource: &ID3D12Resource) {
    let mut barrier = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
    // SAFETY: a borrowed pointer, not released by the barrier, on an open list.
    unsafe {
        barrier.Anonymous.UAV = std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::transmute_copy(resource) });
        list.ResourceBarrier(&[barrier]);
    }
}

/// The ordinary program's root signature (a writable buffer at u1) and pipeline.
fn ordinary(device: &ID3D12Device) -> (ID3D12RootSignature, ID3D12PipelineState) {
    let params = [D3D12_ROOT_PARAMETER1 {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 1, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }];
    let root = crate::pipeline::host::root_signature(device, &params, &[], true).expect("a root signature").0;
    let code = crate::frontbench::compiled(ORDINARY, "cs_6_6", &[]);
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: a borrowed pointer, not released by the description.
        pRootSignature: unsafe { std::mem::transmute_copy(&root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    // SAFETY: live objects and code.
    let pipeline = unsafe { device.CreateComputePipelineState(&desc) }.expect("a compute pipeline");
    (root, pipeline)
}

/// Every mode at the user's output, one after the other, with what it costs. That the tensor cores ran is for the counters
/// to say; here every evaluation must succeed, and DLAA must cost more than nothing.
#[test]
#[ignore = "a measurement on the card, with NVIDIA's runtime: LARP_DLSS_PATH; LARP_STREAMLINE_DIR as in the game; DXC; --test-threads 1"]
fn dlaa_on_the_tensor_cores() {
    let device = crate::host::host().expect("a host device").device.cast::<ID3D12Device>().expect("a device");
    eprintln!("NGX: {:?}; Streamline up: {}", prepare(), crate::streamline::active());
    let ngx = ngx().expect("NGX ready (DLSS available: LARP_DLSS_PATH)");
    let mut b = Bench::new(&device);
    let rgba16 = DXGI_FORMAT_R16G16B16A16_FLOAT;
    let (root, pipeline) = ordinary(&device);
    let to = buffer(&device, 1 << 14, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
    let control = |list: &ID3D12GraphicsCommandList, _: u32| {
        // SAFETY: an open list; what it names lives as long as the test.
        unsafe {
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pipeline);
            list.SetComputeRootUnorderedAccessView(0, to.GetGPUVirtualAddress());
            list.Dispatch(60_000, 1, 1);
        }
        written(list, &to);
    };
    b.nothing();
    b.step("control: an ordinary program", control);

    // What the title hands its upscaler, empty: what a network costs does not go by the picture in it.
    let at = |b: &Bench, size: [u32; 2]| {
        let depth = b.texture(size, DXGI_FORMAT_R32_FLOAT, READ);
        [b.texture(size, rgba16, READ), depth, b.texture(size, DXGI_FORMAT_R16G16_FLOAT, READ)]
    };
    let out = b.texture(OUTPUT, rgba16, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
    let frame = |inputs: &[ID3D12Resource; 3], render: [u32; 2], n: u32| Frame {
        color: inputs[0].as_raw(),
        depth: inputs[1].as_raw(),
        vectors: inputs[2].as_raw(),
        exposure: None,
        out: out.as_raw(),
        jitter: [halton(n as i32 % 32 + 1, 2) - 0.5, halton(n as i32 % 32 + 1, 3) - 0.5],
        scale: [1.0, 1.0],
        render,
        pre_exposure: 1.0,
        frame_ms: 16.7,
        reset: n == 0,
    };
    let sizes = [("DLAA", OUTPUT), ("Quality", [2288, 960])];
    let mut costs = Vec::new();
    for (mode, render) in sizes {
        let inputs = at(&b, render);
        for model in [PRESET_M, 11] {
            let ctx = Context {
                flags: FFX_HDR | FFX_DEPTH_INVERTED | FFX_AUTO_EXPOSURE,
                max_render: render,
                max_upscale: OUTPUT,
                feature: Mutex::new(None),
                refused: Mutex::new(None),
                fsr: None,
                rr: None,
            };
            TURN_MODEL.store(model, Relaxed);
            let feature = {
                let _held = lock();
                make_feature(ngx, &ctx, b.list.as_raw(), render, OUTPUT, true)
            }
            .unwrap_or_else(|| panic!("NGX refused {mode} {}", preset_name(model)));
            TURN_MODEL.store(0, Relaxed);
            b.submit();
            let name = format!("DLSS {mode} {}, {}x{} to {}x{}", preset_name(model), render[0], render[1], OUTPUT[0], OUTPUT[1]);
            costs.push(b.step(&name, |list, n| {
                // SAFETY: an open list and live textures, in the layouts `evaluate` names.
                let result = unsafe { evaluate(ngx, list.as_raw(), &feature, &frame(&inputs, render, n)) };
                assert!(succeeded(result), "the evaluation failed: {result:#x}");
                written(list, &out);
            }));
        }
    }
    if ngx.rr {
        for (mode, render) in sizes {
            let inputs = at(&b, render);
            let decoded = Arc::new(crate::rrdecode::Outputs {
                albedo: b.texture(render, rgba16, READ),
                normal_roughness: b.texture(render, rgba16, READ),
                specular: b.texture(render, rgba16, READ),
                hit_distance: b.texture(render, DXGI_FORMAT_R16_FLOAT, READ),
            });
            let one = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
            let clip = [[1.0, 0.0, 0.0, 0.0], [0.0, 2.4, 0.0, 0.0], [0.0, 0.0, -0.0001, 1.0], [0.0, 0.0, 0.1, 0.0]];
            let guides = crate::rr::Guides { decoded, hit: true, camera: [one, clip] };
            let feature = crate::rr::make(ngx, b.list.as_raw(), render, OUTPUT, create_flags(FFX_HDR | FFX_DEPTH_INVERTED, false))
                .unwrap_or_else(|r| panic!("NGX refused Ray Reconstruction, {mode}: {r:#x}"));
            b.submit();
            let name = format!("DLSS RR {mode}, {}x{} to {}x{}", render[0], render[1], OUTPUT[0], OUTPUT[1]);
            costs.push(b.step(&name, |list, n| {
                // SAFETY: as above, the guides readable too.
                let result = unsafe { crate::rr::evaluate(ngx, list.as_raw(), &feature, &frame(&inputs, render, n), &guides) };
                assert!(succeeded(result), "the evaluation failed: {result:#x}");
                written(list, &out);
            }));
        }
    }
    b.step("control: an ordinary program, again", control);
    b.nothing();
    assert!(costs.iter().all(|ms| *ms > 0.05), "an evaluation that costs the card nothing ran nothing: {costs:?}");
    if let Some(file) = std::env::var_os("LARP_TENSOR_OUT") {
        std::fs::write(file, &b.out).expect("written");
    }
}
