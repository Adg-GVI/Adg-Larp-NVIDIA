//! CGBJ C3DROPIT: the ray-tracing builds' scoped barriers: their values, the line, and real
//! builds on the card under D3D12's debug layer.

use super::*;
use crate::barriers::chain::tests::{alone, debugged, said};
use crate::ported::testcard::{Card, buffer_desc};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32G32B32_FLOAT, DXGI_FORMAT_UNKNOWN};
use windows::core::Interface;

const SITES_ALL: [Site; 7] = [
    Site::BeforeCopy,
    Site::AfterCopy,
    Site::Instances,
    Site::Inputs,
    Site::BeforeBuilds,
    Site::AfterBuilds(false),
    Site::AfterBuilds(true),
];

#[test]
fn the_constants_are_d3d12s() {
    for (ours, theirs) in [
        (SYNC_BUILD, D3D12_BARRIER_SYNC_BUILD_RAYTRACING_ACCELERATION_STRUCTURE.0),
        (SYNC_COPY_RTAS, D3D12_BARRIER_SYNC_COPY_RAYTRACING_ACCELERATION_STRUCTURE.0),
        (SYNC_EMIT_POSTBUILD, D3D12_BARRIER_SYNC_EMIT_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO.0),
        (SYNC_COMPUTE_SHADING, D3D12_BARRIER_SYNC_COMPUTE_SHADING.0),
        (SYNC_ALL_SHADING, D3D12_BARRIER_SYNC_ALL_SHADING.0),
    ] {
        assert_eq!(ours, theirs as u32);
    }
    assert_eq!(ACCESS_RTAS_READ, D3D12_BARRIER_ACCESS_RAYTRACING_ACCELERATION_STRUCTURE_READ.0 as u32);
    assert_eq!(ACCESS_RTAS_WRITE, D3D12_BARRIER_ACCESS_RAYTRACING_ACCELERATION_STRUCTURE_WRITE.0 as u32);
}

/// Each access of a scoped barrier goes with one of its stages (D3D12's table, "Access
/// compatibility"), and who wrote before a place is in its first scope.
#[test]
fn each_scope_names_its_writers_and_legal_accesses() {
    let goes_with = |access: u32| match access {
        ACCESS_UNORDERED_ACCESS => SYNC_COMPUTE_SHADING | SYNC_ALL_SHADING | SYNC_EMIT_POSTBUILD,
        ACCESS_SHADER_RESOURCE => SYNC_COMPUTE_SHADING | SYNC_ALL_SHADING | SYNC_BUILD,
        ACCESS_RTAS_READ => SYNC_COMPUTE_SHADING | SYNC_ALL_SHADING | SYNC_BUILD | SYNC_COPY_RTAS | SYNC_EMIT_POSTBUILD,
        ACCESS_RTAS_WRITE => SYNC_BUILD | SYNC_COPY_RTAS,
        ACCESS_COPY_SOURCE => SYNC_COPY,
        a => panic!("access {a:#x}"),
    };
    for tracers in [SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING] {
        for site in SITES_ALL {
            let Global { sync, access } = site.scoped(tracers);
            for side in 0..2 {
                for bit in (0..32).map(|b| 1 << b).filter(|b| access[side] & b != 0) {
                    assert!(goes_with(bit) & sync[side] != 0, "{site:?} side {side} access {bit:#x} sync {:#x}", sync[side]);
                }
                assert_ne!(sync[side] & (SYNC_COMPUTE_SHADING | SYNC_BUILD), 0);
            }
        }
        // What overwrites in place waits for who traces it.
        for site in [Site::BeforeCopy, Site::Instances, Site::BeforeBuilds] {
            assert_eq!(site.scoped(tracers).sync[0] & tracers, tracers, "{site:?}");
        }
        for site in [Site::AfterCopy, Site::AfterBuilds(false), Site::AfterBuilds(true)] {
            assert_eq!(site.scoped(tracers).sync[1] & tracers, tracers, "{site:?}");
        }
    }
    // The copies of positions are compute's, behind the builds' first barrier.
    assert_ne!(Site::AfterBuilds(true).scoped(SYNC_COMPUTE_SHADING).sync[0] & SYNC_COMPUTE_SHADING, 0);
}

#[test]
fn the_line_checks_itself() {
    let mut chain = [0; chain::COUNTS];
    (chain[chain::CALLS], chain[chain::SENT], chain[chain::OWED], chain[chain::WAITS], chain[chain::COVERED]) = (900, 898, 40, 30, 9);
    let now: All = (chain, [12, 3, 8, 1, 2]);
    let line = text(5, &([0; chain::COUNTS], [0; 5]), &now);
    assert!(line.starts_with("c3dropit card: waits="), "{line}");
    assert!(line.contains(" frames=5 title_calls=900 ") && line.contains(" rt_places=12 rt_full=3 rt_scoped=8 rt_left=1 "), "{line}");
    assert!(line.ends_with("check=ok"), "{line}");
    for broken in [(chain::LOST, 1), (chain::SENT, 901), (chain::SENT, 1), (chain::WAITS, 32)] {
        let mut c = chain;
        c[broken.0] = broken.1;
        assert!(!adds_up(&(c, now.1)), "{broken:?}");
    }
    assert!(!adds_up(&(chain, [900, 3, 8, 1, 2])));
}

// ---- real builds ----

const TRIANGLES: u32 = 100_000;

/// Writes the triangles (`kind` 0), their copy (1) and one instance of the structure at the
/// address in the constants (2).
const WRITE: &str = "RWByteAddressBuffer b : register(u0); cbuffer C : register(b0) { uint kind, count, lo, hi; };
    [numthreads(64, 1, 1)] void main(uint3 id : SV_DispatchThreadID) {
        if (id.x >= count) return;
        if (kind == 2u) {
            b.Store4(0, uint4(0x3f800000u, 0u, 0u, 0u)); b.Store4(16, uint4(0u, 0x3f800000u, 0u, 0u));
            b.Store4(32, uint4(0u, 0u, 0x3f800000u, 0u)); b.Store4(48, uint4(0xff000000u, 0u, lo, hi));
            return;
        }
        float a = id.x * 0.37f; float s = 0.0f;
        for (uint k = 1u; k < 200u; k++) s += sin(a * k) / k;
        b.Store3(12u * id.x, asuint(float3(id.x % 331u + s, id.x / 993u, sin(a) * 5.0f)));
    }";

struct Scene {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

fn made(card: &Card, size: u64, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation.
    unsafe {
        card.device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer_desc(size, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), state, None, &mut made)
            .expect("a buffer");
    }
    made.expect("a buffer")
}

fn at(buffer: &ID3D12Resource) -> u64 {
    // SAFETY: a live buffer.
    unsafe { buffer.GetGPUVirtualAddress() }
}

impl Scene {
    fn write(&self, card: &Card, into: &ID3D12Resource, constants: [u32; 4]) {
        // SAFETY: an open list, live objects.
        unsafe {
            card.list.SetComputeRootSignature(&self.root);
            card.list.SetPipelineState(&self.pso);
            card.list.SetComputeRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0);
            card.list.SetComputeRootUnorderedAccessView(1, at(into));
            card.list.Dispatch(constants[1].div_ceil(64), 1, 1);
        }
    }
}

/// The barrier of `site` as `crate::rt` records it with the cut off or on.
fn barrier(card: &Card, scoped: bool, site: Site) {
    if scoped {
        let list = chain::List::new(card.list.clone()).expect("a list");
        crate::barriers::on_list(&list, site.scoped(SYNC_COMPUTE_SHADING));
        return;
    }
    // SAFETY: an open list.
    unsafe {
        card.list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Anonymous: D3D12_RESOURCE_BARRIER_0 { UAV: Default::default() },
            ..Default::default()
        }])
    };
}

/// The calls of `crate::rt` on one list: a bottom level of triangles a pass just wrote, with the
/// copy of its positions and its compacted size, a top level of an instance a pass just wrote, a
/// structure's copy. The bottom level's compacted size and its serialized bytes.
/// (`written`: the triangles are; else the buffer is as it was made.)
fn builds(card: &mut Card, scoped: bool, written: bool) -> (u64, Vec<u32>) {
    let (root, pso) = chain::tests::program(card, WRITE, 4);
    let scene = Scene { root, pso };
    let l4: ID3D12GraphicsCommandList4 = card.list.cast().expect("a list that builds");
    let device: ID3D12Device5 = card.device.cast().expect("a device that builds");
    let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    let bytes = 36 * u64::from(TRIANGLES);
    let (triangles, positions, instances) = (made(card, bytes, uav), made(card, bytes, uav), made(card, 256, uav));
    let geometry = D3D12_RAYTRACING_GEOMETRY_DESC {
        Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
        Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
        Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
            Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                IndexFormat: DXGI_FORMAT_UNKNOWN,
                VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                VertexCount: 3 * TRIANGLES,
                VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: at(&triangles), StrideInBytes: 12 },
                ..Default::default()
            },
        },
    };
    let inputs = |top: bool| D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
        Type: if top { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL } else { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL },
        Flags: if top { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_NONE } else { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_COMPACTION },
        NumDescs: 1,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        Anonymous: if top {
            D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: at(&instances) }
        } else {
            D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: &geometry }
        },
    };
    let mut scratches = Vec::new();
    let mut level = |top: bool| {
        let inputs = inputs(top);
        let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        // SAFETY: plain query; the geometry lives through it.
        unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
        let structure = made(card, info.ResultDataMaxSizeInBytes, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE);
        let scratch = made(card, info.ScratchDataSizeInBytes.max(256), uav);
        let desc = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
            DestAccelerationStructureData: at(&structure),
            Inputs: inputs,
            SourceAccelerationStructureData: 0,
            ScratchAccelerationStructureData: at(&scratch),
        };
        scratches.push(scratch);
        (structure, desc, info.ResultDataMaxSizeInBytes)
    };
    let (bottom, bottom_desc, size) = level(false);
    let (top, top_desc, _) = level(true);
    let copy = made(card, size, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE);
    let (post, _, post_at) = card.shared(256);
    let (back, data, _) = card.shared(256);
    let transition = |from, to| crate::host::transition(&post, from, to);
    // SAFETY: an open list, live objects.
    unsafe {
        // The bottom level.
        scene.write(card, &triangles, [0, if written { 3 * TRIANGLES } else { 0 }, 0, 0]);
        barrier(card, scoped, Site::Inputs);
        barrier(card, scoped, Site::BeforeBuilds);
        card.list.ResourceBarrier(&[transition(D3D12_RESOURCE_STATE_COMMON, uav)]);
        scene.write(card, &positions, [1, 3 * TRIANGLES, 0, 0]);
        let info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC {
            DestBuffer: post_at,
            InfoType: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_COMPACTED_SIZE,
        };
        l4.BuildRaytracingAccelerationStructure(&bottom_desc, Some(&[info]));
        barrier(card, scoped, Site::AfterBuilds(true));
        card.list.ResourceBarrier(&[transition(uav, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        card.list.CopyBufferRegion(&back, 0, &post, 0, 8);
        card.list.ResourceBarrier(&[transition(D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON)]);
        // The top level.
        barrier(card, scoped, Site::Instances);
        let gpu = at(&bottom);
        scene.write(card, &instances, [2, 1, gpu as u32, (gpu >> 32) as u32]);
        barrier(card, scoped, Site::Inputs);
        barrier(card, scoped, Site::BeforeBuilds);
        l4.BuildRaytracingAccelerationStructure(&top_desc, None);
        barrier(card, scoped, Site::AfterBuilds(false));
        // A copy.
        barrier(card, scoped, Site::BeforeCopy);
        l4.CopyRaytracingAccelerationStructure(at(&copy), at(&bottom), D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_CLONE);
        barrier(card, scoped, Site::AfterCopy);
    }
    card.run();
    // SAFETY: the shared buffer's words, once the fence is signalled.
    let compacted = unsafe { data.cast::<u64>().read_volatile() };
    // The copy serialized: its bytes say what was built.
    let (sized, words, sized_at) = card.shared(256);
    // SAFETY: an open list, live objects.
    let len = unsafe {
        card.list.ResourceBarrier(&[crate::host::transition(&sized, D3D12_RESOURCE_STATE_COMMON, uav)]);
        let info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC {
            DestBuffer: sized_at,
            InfoType: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_SERIALIZATION,
        };
        l4.EmitRaytracingAccelerationStructurePostbuildInfo(&info, &[at(&copy)]);
        card.run();
        words.cast::<u64>().read_volatile()
    };
    let (serial, (bytes, out, _)) = (made(card, len, uav), card.shared(len));
    // SAFETY: an open list, live objects; the mapped words once the fence is signalled.
    let words = unsafe {
        card.list.ResourceBarrier(&[crate::host::transition(&serial, D3D12_RESOURCE_STATE_COMMON, uav)]);
        l4.CopyRaytracingAccelerationStructure(at(&serial), at(&copy), D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_SERIALIZE);
        card.list.ResourceBarrier(&[crate::host::transition(&serial, uav, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        card.list.CopyBufferRegion(&bytes, 0, &serial, 0, len);
        card.run();
        std::slice::from_raw_parts(out.cast::<u32>(), len as usize / 4).to_vec()
    };
    drop((top, scratches));
    (compacted, words)
}

/// Words that differ.
fn differing(a: &[u32], b: &[u32]) -> usize {
    a.len().abs_diff(b.len()) + a.iter().zip(b).filter(|(a, b)| a != b).count()
}

#[test]
fn scoped_builds_on_the_card_are_the_full_barriers() {
    alone("cardwaits::tests::debug_layer_child");
}

#[test]
#[ignore = "a process of its own: scoped_builds_on_the_card_are_the_full_barriers"]
fn debug_layer_child() {
    let Some((mut card, queue)) = debugged() else {
        println!("no debug layer on this system");
        return;
    };
    let full = builds(&mut card, false, true);
    let before = said(&queue);
    assert_ne!(builds(&mut card, false, false).0, full.0, "triangles not written in time show in the compacted size");
    // What runs of the same barriers differ in (the build is not the same twice).
    let noise = (0..3).map(|_| differing(&full.1, &builds(&mut card, false, true).1)).max().unwrap_or(0);
    said(&queue);
    let mut after = Vec::new();
    for _ in 0..4 {
        let scoped = builds(&mut card, true, true);
        after.extend(said(&queue));
        assert_eq!(scoped.0, full.0, "the compacted size");
        let n = differing(&full.1, &scoped.1);
        assert!(n <= noise + noise / 10, "{n} words differ, {noise} between two runs with full barriers");
    }
    println!("compacted {} of {} words, noise {noise}; full: {before:#?}\nscoped: {after:#?}", full.0, full.1.len());
    assert!(full.0 > 0);
    let id = |m: &String| m.split(' ').next().map(str::to_owned);
    assert!(after.iter().all(|m| before.iter().any(|b| id(b) == id(m))), "{after:#?}");
}
