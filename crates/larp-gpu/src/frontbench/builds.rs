// C4RTSIZES. SPDX-License-Identifier: GPL-3.0-or-later
//! What the title's updates of its ray-tracing structures cost the card, with and without an ask for the compacted size behind each, in
//! calls of sixteen as the title makes them and joined (`crate::rt::join`), what its top levels cost, and whether draws behind them run
//! beside them (docs/topics/core3-card.md "Ideas held against the card first"). And what a loop costs
//! that reads the same constants at each step (`loopreads.hlsl`). Measurements, run by hand.

use super::*;

/// Structures a list updates, the geometries of each and the triangles of a geometry: as the title's calls of a frame (c4order1).
const LEVELS: u32 = 48;
const PARTS: u32 = 3;
const PART: u32 = 933;

struct Level {
    /// Its full build, and its update in place.
    build: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC,
    update: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC,
    /// What the two point at.
    _geometry: Box<[D3D12_RAYTRACING_GEOMETRY_DESC; PARTS as usize]>,
    _memory: [ID3D12Resource; 2],
}

/// `words` in card memory.
fn filled(b: &mut Bench, words: &[u32]) -> ID3D12Resource {
    let size = size_of_val(words) as u64;
    let (from, to) = (buffer(&b.card, D3D12_HEAP_TYPE_UPLOAD, size, false), buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, size, true));
    // SAFETY: a mapping of that many bytes; the open list, two live buffers of one size, run and waited for before `from` goes.
    unsafe {
        let mut data = std::ptr::null_mut();
        from.Map(0, None, Some(&mut data)).expect("mapped");
        std::ptr::copy_nonoverlapping(words.as_ptr(), data.cast::<u32>(), words.len());
        from.Unmap(0, None);
        b.card.list.CopyBufferRegion(&to, 0, &from, 0, size);
    }
    b.card.run();
    to
}

fn structure_memory(card: &Card, size: u64) -> ID3D12Resource {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = buffer_desc(size, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
    let state = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation.
    unsafe { card.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.expect("a structure's memory");
    made.expect("a structure's memory")
}

/// Structures over the triangles at `triangles` that take updates and can be compacted, asked for with `more` flags; not built yet.
fn levels(b: &Bench, triangles: u64, more: i32) -> Vec<Level> {
    let device: ID3D12Device5 = b.card.device.cast().expect("a device that builds");
    let flags = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE.0
        | D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_COMPACTION.0
        | more;
    let level = |n: u32| {
        let geometry: Box<[_; PARTS as usize]> = Box::new(std::array::from_fn(|k| D3D12_RAYTRACING_GEOMETRY_DESC {
            Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
            Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
            Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                    IndexFormat: DXGI_FORMAT_UNKNOWN,
                    VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                    VertexCount: 3 * PART,
                    VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE {
                        StartAddress: triangles + u64::from((n * PARTS + k as u32) * PART) * 36,
                        StrideInBytes: 12,
                    },
                    ..Default::default()
                },
            },
        }));
        let inputs = |flags: i32| D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
            Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS(flags),
            NumDescs: PARTS,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: geometry.as_ptr() },
        };
        let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        // SAFETY: a plain question; the geometry lives through it.
        unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs(flags), &mut info) };
        let scratch = info.ScratchDataSizeInBytes.max(info.UpdateScratchDataSizeInBytes).max(256);
        let memory = [structure_memory(&b.card, info.ResultDataMaxSizeInBytes), buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, scratch, true)];
        // SAFETY: live buffers.
        let [at, scratch] = [0, 1].map(|k| unsafe { memory[k].GetGPUVirtualAddress() });
        let desc = |flags, from| D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
            DestAccelerationStructureData: at,
            Inputs: inputs(flags),
            SourceAccelerationStructureData: from,
            ScratchAccelerationStructureData: scratch,
        };
        let update = flags | D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE.0;
        Level { build: desc(flags, 0), update: desc(update, at), _geometry: geometry, _memory: memory }
    };
    (0..LEVELS).map(level).collect()
}

/// Top levels a list builds and the instances of each: as the title's last call of a frame (c4order1, c3loose7).
const TOPS: u32 = 5;
const INSTANCES: u32 = 1700;

/// Top levels over `levels`, their instances side by side in a square, asked for with `flags`; what they point at.
fn tops(b: &mut Bench, levels: &[Level], flags: i32) -> (Vec<D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC>, Vec<ID3D12Resource>) {
    let device: ID3D12Device5 = b.card.device.cast().expect("a device that builds");
    let instance = |n: u32| {
        let to = levels[n as usize % levels.len()].build.DestAccelerationStructureData;
        let (one, zero) = (1f32.to_bits(), 0);
        let [x, z] = [n % 41, n / 41].map(|p| (p as f32 * 20.0).to_bits());
        let ids = [n | 0xff00_0000, 0, to as u32, (to >> 32) as u32];
        [one, zero, zero, x, zero, one, zero, zero, zero, zero, one, z, ids[0], ids[1], ids[2], ids[3]]
    };
    let words: Vec<u32> = (0..INSTANCES).flat_map(instance).collect();
    let instances = filled(b, &words);
    let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
        Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
        Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS(flags),
        NumDescs: INSTANCES,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        // SAFETY: a live buffer.
        Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: unsafe { instances.GetGPUVirtualAddress() } },
    };
    let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
    // SAFETY: a plain question.
    unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
    let mut memory = vec![instances];
    let one = |_| {
        let to = structure_memory(&b.card, info.ResultDataMaxSizeInBytes);
        let scratch = buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, info.ScratchDataSizeInBytes.max(256), true);
        // SAFETY: live buffers.
        let [at, from] = [&to, &scratch].map(|r| unsafe { r.GetGPUVirtualAddress() });
        memory.extend([to, scratch]);
        D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
            DestAccelerationStructureData: at,
            Inputs: inputs,
            SourceAccelerationStructureData: 0,
            ScratchAccelerationStructureData: from,
        }
    };
    ((0..TOPS).map(one).collect(), memory)
}

/// Builds each of `levels` (`update`: updates it) in calls of sixteen held for each other (`crate::rt::join`), its compacted
/// size into `to`, then records what `then` does.
fn joined(l: &ID3D12GraphicsCommandList6, levels: &[Level], update: bool, to: Option<u64>, then: impl Fn(&crate::barriers::chain::List)) {
    let list = crate::barriers::chain::List::new(l.cast().expect("a list")).expect("a list");
    let of = |(n, x): (usize, &Level)| (if update { x.update } else { x.build }, to.map(|at| size_to(at + 8 * n as u64)));
    let mut all = levels.iter().enumerate().map(of).peekable();
    while all.peek().is_some() {
        let call = crate::rt::join::of_test(all.by_ref().take(16));
        let held = match list.builds() {
            None => call,
            Some(mut held) => {
                held.add(call);
                held
            }
        };
        list.hold_builds(held);
    }
    then(&list);
}

/// An ask for the compacted size, written to `to`.
fn size_to(to: u64) -> D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC {
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC {
        DestBuffer: to,
        InfoType: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_COMPACTED_SIZE,
    }
}

#[test]
#[ignore = "a measurement on the card, about 30 s; run by hand (DXC: the compiler)"]
fn c4card_builds_bench() {
    let mut b = Bench::new();
    let vertex = |v: u32| {
        let t = v / 3;
        let near = |by: u32| (v.wrapping_mul(by) >> 7 & 255) as f32 / 256.0;
        [(t % 31) as f32 + near(2_654_435_761), (t / 31 % 31) as f32 + near(40_503), near(2_246_822_519)].map(f32::to_bits)
    };
    let words: Vec<u32> = (0..LEVELS * PARTS * PART * 3).flat_map(vertex).collect();
    let triangles = filled(&mut b, &words);
    let (_host, sizes, in_host) = b.card.shared(4096);
    let on_card = buffer(&b.card, D3D12_HEAP_TYPE_DEFAULT, 4096, true);
    // SAFETY (all steps): calls into an open list of ours with live objects; the sizes lie inside their buffers.
    let (triangles, on_card) = unsafe { (triangles.GetGPUVirtualAddress(), on_card.GetGPUVirtualAddress()) };
    let p = b.mesh(&[("ATTR", 6), ("VERTS", 40), ("PRIMS", 40), ("SAID", 40), ("USED", 40)]);
    let barrier = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
    let wait = |l: &ID3D12GraphicsCommandList6| unsafe { l.ResourceBarrier(std::slice::from_ref(&barrier)) };
    let draws = |l: &ID3D12GraphicsCommandList6| unsafe {
        l.SetPipelineState(&p);
        (0..600).for_each(|_| l.DispatchMesh(8, 1, 1));
    };
    for (flags, more) in [
        ("no preference", 0),
        ("fast build", D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_BUILD.0),
        ("fast trace", D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE.0),
    ] {
        println!("{flags}: {LEVELS} structures of {PARTS} geometries, {} triangles each", PARTS * PART);
        let levels = levels(&b, triangles, more);
        let one = |l: &ID3D12GraphicsCommandList6, desc: &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC, to: Option<u64>| unsafe {
            let ask = to.map(size_to);
            l.BuildRaytracingAccelerationStructure(desc, ask.as_ref().map(std::slice::from_ref));
        };
        let to = |at: u64, k: u32| Some(at + 8 * u64::from(k));
        b.step("full builds, a size of each", false, LEVELS, |l, k| one(l, &levels[k as usize].build, to(in_host, k)));
        // SAFETY: the shared buffer's words, once the list has run.
        let of = |k: u32| unsafe { sizes.cast::<u64>().add(k as usize).read_volatile() };
        let built: Vec<u64> = (0..LEVELS).map(of).collect();
        assert!(built.iter().all(|&n| n > 0), "each has its compacted size");
        b.step("full builds", false, LEVELS, |l, k| one(l, &levels[k as usize].build, None));
        for _ in 0..2 {
            b.step("updates, a size of each", false, LEVELS, |l, k| one(l, &levels[k as usize].update, to(in_host, k)));
            assert!((0..LEVELS).all(|k| of(k) == built[k as usize]), "an update leaves the compacted size as it is");
            b.step("updates", false, LEVELS, |l, k| one(l, &levels[k as usize].update, None));
        }
        b.step("updates, a size of each in card memory", false, LEVELS, |l, k| one(l, &levels[k as usize].update, to(on_card, k)));
        b.step("updates, a wait and all sizes in one ask behind them", false, LEVELS, |l, k| {
            one(l, &levels[k as usize].update, None);
            if k == LEVELS - 1 {
                wait(l);
                let at: Vec<u64> = levels.iter().map(|x| x.update.DestAccelerationStructureData).collect();
                unsafe { l.EmitRaytracingAccelerationStructurePostbuildInfo(&size_to(in_host), &at) };
            }
        });
        b.step("updates, a wait behind each", false, LEVELS, |l, k| {
            one(l, &levels[k as usize].update, None);
            wait(l);
        });
        // The builds held run ahead of whatever is recorded next, by any way into the list: their sizes are theirs, and the
        // ask behind them sees them built.
        for dispatch in [false, true] {
            // SAFETY: the shared buffer's words, which no list writes now.
            (0..2 * LEVELS).for_each(|k| unsafe { sizes.cast::<u64>().add(k as usize).write_volatile(0) });
            b.step("full builds held in calls of 16, the sizes asked again behind them", false, 1, |l, _| {
                joined(l, &levels, false, Some(in_host), |list| {
                    let l: ID3D12GraphicsCommandList6 = if dispatch { list.dispatching(false) } else { &**list }.cast().expect("a list");
                    let at: Vec<u64> = levels.iter().map(|x| x.update.DestAccelerationStructureData).collect();
                    unsafe { l.EmitRaytracingAccelerationStructurePostbuildInfo(&size_to(in_host + 8 * u64::from(LEVELS)), &at) };
                });
            });
            assert!((0..2 * LEVELS).all(|k| of(k) == built[(k % LEVELS) as usize]), "held builds are the builds");
        }
        b.step("updates in calls of 16, a wait ahead of and behind each, in all", false, 1, |l, _| {
            for call in levels.chunks(16) {
                wait(l);
                call.iter().for_each(|x| one(l, &x.update, None));
                wait(l);
            }
        });
        b.step("updates in calls of 16 held for each other, in all", false, 1, |l, _| {
            joined(l, &levels, true, None, |list| unsafe { list.ResourceBarrier(std::slice::from_ref(&barrier)) });
        });
        let (desc, _memory) = tops(&mut b, &levels, more);
        b.step("five top levels of 1700, in all", false, 1, |l, _| desc.iter().for_each(|d| one(l, d, None)));
        b.step("one top level of 1700", false, 1, |l, _| one(l, &desc[0], None));
        let all = |l: &ID3D12GraphicsCommandList6| levels.iter().for_each(|x| one(l, &x.update, None));
        b.step("600 draws alone, in all", false, 1, |l, _| draws(l));
        b.step("the updates alone, in all", false, 1, |l, _| all(l));
        b.step("the updates, a wait, 600 draws, in all", false, 1, |l, _| {
            all(l);
            wait(l);
            draws(l);
        });
        b.step("the updates, 600 draws beside them, in all", false, 1, |l, _| {
            all(l);
            draws(l);
        });
    }
}

#[test]
#[ignore = "a measurement on the card, some seconds; run by hand (DXC: the compiler)"]
fn c4card_loop_reads_bench() {
    const SOURCE: &str = include_str!("loopreads.hlsl");
    /// Views in the heap: the constants', then the field's.
    const VIEWS: u32 = 16;
    const STEPS: u32 = 1000;
    let mut b = Bench::new();
    let seen = D3D12_SHADER_VISIBILITY_ALL;
    let view = |kind| D3D12_ROOT_PARAMETER1 {
        ParameterType: kind,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 1, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
        },
        ShaderVisibility: seen,
    };
    let params = [
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 16 },
            },
            ShaderVisibility: seen,
        },
        view(D3D12_ROOT_PARAMETER_TYPE_SRV),
        view(D3D12_ROOT_PARAMETER_TYPE_UAV),
    ];
    let root = crate::pipeline::host::root_signature(&b.card.device, &params, &[], true).expect("a root signature").0;
    // The list of views, then sixteen sets of constants, then the field.
    let small = |k: u32| (0.001 + (k % 97) as f32 * 1e-5).to_bits();
    let list = filled(&mut b, &(0..64).map(|k| k % (VIEWS - 1)).collect::<Vec<_>>());
    let sets: Vec<_> = (0..VIEWS - 1).map(|n| filled(&mut b, &(0..1024).map(|k| small(k * 7 + n)).collect::<Vec<_>>())).collect();
    let field = filled(&mut b, &(0..4096).map(small).collect::<Vec<_>>());
    // SAFETY: plain creations; the descriptions and the heap's places are live and whole.
    let heap: ID3D12DescriptorHeap = unsafe {
        let device = &b.card.device;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: VIEWS,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&desc).expect("a heap");
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        for (n, of) in sets.iter().chain([&field]).enumerate() {
            let words = if n as u32 == VIEWS - 1 { 4096 } else { 1024 };
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV { FirstElement: 0, NumElements: words, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAG_RAW },
                },
            };
            let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + n * step };
            device.CreateShaderResourceView(of, Some(&desc), at);
        }
        heap
    };
    let pipeline = |views: u32, before: u32| {
        let cs = compiled(SOURCE, "cs_6_6", &[("VIEWS", views), ("BEFORE", before)]);
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer, not released by the description.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            CS: code(&cs),
            ..Default::default()
        };
        // SAFETY: live objects.
        unsafe { b.card.device.CreateComputePipelineState::<ID3D12PipelineState>(&desc) }.expect("a compute pipeline")
    };
    let made: Vec<_> = [4, 15].into_iter().flat_map(|views| [0, 1, 2].map(|before| (views, before, pipeline(views, before)))).collect();
    let words: [u32; 16] = std::array::from_fn(|k| [0, STEPS, VIEWS - 1, 0, 64][k.min(4)]);
    let mut kept: Vec<Vec<u32>> = Vec::new();
    // SAFETY (all steps): calls into an open list of ours with live objects.
    let (list, out) = unsafe { (list.GetGPUVirtualAddress(), b.data.GetGPUVirtualAddress()) };
    for groups in [1, 64, 2048] {
        for (views, before, p) in &made {
            let where_ = ["all reads in the loop", "views picked before it", "constants read before it too"][*before as usize];
            // (Ten runs of STEPS steps: the time is said for one step of all groups.)
            b.step(&format!("{groups} groups of 32, {views} views: {where_}"), true, 10 * STEPS, |l, k| {
                if k % STEPS == 0 {
                    let wait = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
                    unsafe {
                        l.SetDescriptorHeaps(&[Some(heap.clone())]);
                        l.SetComputeRootSignature(&root);
                        l.SetPipelineState(p);
                        l.SetComputeRoot32BitConstants(0, 16, words.as_ptr().cast(), 0);
                        l.SetComputeRootShaderResourceView(1, list);
                        l.SetComputeRootUnorderedAccessView(2, out);
                        l.Dispatch(groups, 1, 1);
                        l.ResourceBarrier(std::slice::from_ref(&wait));
                    }
                }
            });
            // What it wrote: the same wherever the reads stand.
            let (back, read, _) = b.card.shared(4096);
            // SAFETY: the open list, live buffers; the words once it has run.
            let wrote = unsafe {
                b.card.list.CopyBufferRegion(&back, 0, &b.data, 0, 4096);
                b.card.run();
                std::slice::from_raw_parts(read.cast::<u32>(), 1024).to_vec()
            };
            match before {
                0 => kept.push(wrote),
                _ => assert!(kept.last() == Some(&wrote), "another result: {where_}"),
            }
        }
    }
}
