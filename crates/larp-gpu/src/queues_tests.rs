//! C4ASYNC: a host list of the compute type, with what the layer records into one, through a whole submission on
//! the host's compute queue, under D3D12's debug layer (docs/topics/core3-card.md "The title's compute queue").

use super::*;
use crate::barriers::chain::tests::{alone, said};
use crate::barriers::{ACCESS_COPY_SOURCE, ACCESS_SHADER_RESOURCE, LAYOUT_COMMON, LAYOUT_UNORDERED_ACCESS, WHOLE, Wait, compute_side};
use crate::hostmem::Pool;
use crate::ported::testcard::compute_program;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32_UINT, DXGI_SAMPLE_DESC};
use windows::core::Interface;

/// Adds its place and one to each word.
const ADD: &str = "RWByteAddressBuffer b : register(u0);
    [numthreads(64, 1, 1)] void main(uint3 id : SV_DispatchThreadID) { b.Store(4u * id.x, b.Load(4u * id.x) + id.x + 1u); }";
const WORDS: u64 = 4096;

#[test]
fn c4async_a_compute_list_runs_on_the_compute_queue() {
    alone("queues::tests::c4async_child");
}

#[test]
#[ignore = "a process of its own: c4async_a_compute_list_runs_on_the_compute_queue"]
fn c4async_child() {
    // SAFETY: the one test of this process, before anything reads them.
    unsafe {
        std::env::set_var("LARP_COMPUTE_QUEUE", "1");
        std::env::set_var("LARP_D3D12_DEBUG", "1");
    }
    let host = crate::host::host().expect("a host device");
    let messages = host.device.cast::<ID3D12InfoQueue>().ok();
    if messages.is_none() {
        println!("no debug layer on this system");
    }
    let told = |when: &str| {
        let all = messages.as_ref().map(said).unwrap_or_default();
        assert!(all.is_empty(), "{when}: {all:#?}");
    };
    if let Some(queue) = &messages {
        said(queue); // what the making of the device says
    }
    let kind = lists_on(COMPUTE);
    assert_eq!((kind, lists_on(GRAPHICS)), (crate::allocators::COMPUTE, crate::allocators::DIRECT));

    let root = crate::host::root_signature_from_params(
        &host.device,
        &[crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0)],
    )
    .expect("a root signature");
    let code = compute_program(ADD);
    // SAFETY: the code and root signature live through the call.
    let program: ID3D12PipelineState = unsafe {
        host.device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        })
    }
    .expect("a pipeline");
    let made = |format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS, layout: D3D12_BARRIER_LAYOUT| {
        let desc = D3D12_RESOURCE_DESC1 {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 64,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: flags,
            ..Default::default()
        };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let device: ID3D12Device10 = host.device.cast().expect("ID3D12Device10");
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe {
            device
                .CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, &desc, layout, None, None, None, &mut made)
                .expect("a texture");
        }
        made.expect("a texture")
    };
    let texture = made(DXGI_FORMAT_R32_UINT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS);
    // A depth texture and its colour twin, which the title's barriers copy between (`HostList::twin_in`, `twin_out`).
    let depth = made(DXGI_FORMAT_D32_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_BARRIER_LAYOUT_COMMON);
    let colour = made(DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_BARRIER_LAYOUT_COMMON);
    let words = host.uav_buffer(Pool::Bind, 4 * WORDS).expect("a buffer");
    let through = host.uav_buffer(Pool::Bind, 4 * WORDS).expect("a buffer");
    let (back, data) = host.shared_scratch(Pool::Bind, 4 * WORDS).expect("a buffer");
    told("the test's objects");

    let list = host.new_list_of(kind, true).expect("a list");
    // SAFETY: a plain query.
    assert_eq!(unsafe { list.list.GetType() }, D3D12_COMMAND_LIST_TYPE_COMPUTE);
    for round in 1..=3u32 {
        if round > 1 {
            list.reset();
        }
        // The title's list goes on in this one (it was split at a fence write or a wait).
        crate::draw::State::default().replay(&list);
        // The layer's own barriers around its work in the title's lists.
        crate::barriers::sync_wait(&list);
        // SAFETY: an open list; live objects, the submission waited for before they go.
        unsafe {
            list.list.SetComputeRootSignature(&root);
            list.list.SetPipelineState(&program);
            list.list.SetComputeRootUnorderedAccessView(0, words.GetGPUVirtualAddress());
            list.list.Dispatch((WORDS / 64) as u32, 1, 1);
        }
        crate::barriers::before_compute(&list);
        crate::barriers::wait(&list, Wait::ClampAfter);
        crate::barriers::wait(&list, Wait::CopyBefore);
        // SAFETY: as above.
        unsafe {
            list.list.CopyBufferRegion(&through, 0, &words, 0, 4 * WORDS);
            // A prelude's buffer, copied to and then read.
            list.list.ResourceBarrier(&[crate::host::transition(
                &through,
                D3D12_RESOURCE_STATE_COPY_DEST,
                list.may_read(D3D12_RESOURCE_STATE_GENERIC_READ),
            )]);
        }
        crate::barriers::wait(&list, Wait::CopyBetween);
        // SAFETY: as above.
        unsafe { list.list.CopyBufferRegion(&back, 0, &through, 0, 4 * WORDS) };
        crate::barriers::wait(&list, Wait::CopyAfter);
        // A texture as the title's compute lists hold it, for the layer's reads and copies and back.
        for (layout, access) in [(LAYOUT_UNORDERED_ACCESS, ACCESS_SHADER_RESOURCE), (LAYOUT_UNORDERED_ACCESS, ACCESS_COPY_SOURCE)] {
            let [there, home] = crate::barriers::around(&texture, WHOLE, layout, access);
            crate::barriers::record_textures(&list.list, &[there]);
            crate::barriers::record_textures(&list.list, &[home]);
        }
        // SAFETY: as above.
        unsafe {
            list.list.CopyResource(&colour, &depth);
        }
        crate::barriers::wait(&list, Wait::CopyBetween);
        // SAFETY: as above.
        unsafe {
            list.list.CopyResource(&depth, &colour);
        }
        crate::barriers::wait(&list, Wait::CopyAfter);
        // Each stage the title's mapping gives with each access, as a compute list may name them.
        for (sync, access) in [
            (0x1, 0), (0x4, 0x4), (0x8, 0x1), (0x18, 0x80), (0x90, 0x80), (0x1000, 0x80), (0x10, 0x10), (0x20, 0x20), (0x20, 0x40),
            (0x40, 0x8), (0x80, 0x10), (0x90, 0x90), (0x200, 0x800), (0x210, 0x880), (0x290, 0x880), (0x400, 0x1000), (0x400, 0x2000), (0x880, 0x280),
        ] {
            let (_, access, sync, refused) = compute_side((LAYOUT_COMMON, access, sync));
            assert!(!refused);
            crate::barriers::record_global(&list, crate::barriers::Global { sync: [sync; 2], access: [access; 2] });
        }
        told("the recording");
        list.close();
        told("the close");
        host.execute(&[&list]);
        told("the submission");
        // SAFETY: the submission was waited for; the mapping of a buffer of that many words.
        let got = unsafe { std::slice::from_raw_parts(data.cast::<u32>(), WORDS as usize) };
        for (i, &word) in got.iter().enumerate() {
            assert_eq!(word, round * (i as u32 + 1), "word {i} of round {round}");
        }
    }
    // Layouts a compute list may not name, and what the rest keep.
    assert_eq!([2, 4, 5, 9, 10, 11, 19].map(|l| compute_side((l, 0, 1))), [(LAYOUT_COMMON, 0, 1, true); 7]);
    assert_eq!(compute_side((6, 0x80, 0x90)), (6, 0x80, 0x80, false));
    assert_eq!(compute_side((3, 0x10, 0x80)), (3, 0x10, 0x80, false));
    println!("three rounds on the compute queue, the debug layer {}", if messages.is_some() { "silent" } else { "not there" });
}
