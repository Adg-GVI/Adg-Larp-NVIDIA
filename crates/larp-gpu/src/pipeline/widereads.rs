//! C3CPU: what `larp_shader`'s wide reads rest on (`emit/bitcode/reach.rs`; docs/topics/shader-size.md
//! "Fewer instructions for the driver"): on the card, a raw read of four dwords gives each dword its
//! own bound. The ones inside the view are read, the ones past its end are 0.

use crate::ported::testcard::{Card, compute_program, word};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_TYPELESS;
use windows::core::Interface;

const READ: &str = "ByteAddressBuffer t : register(t0); RWByteAddressBuffer o : register(u0);
    [numthreads(16, 1, 1)] void main(uint i : SV_GroupIndex) {
        uint at = i < 14 ? i * 4 : i == 14 ? 0x7fffffc0u : 0xbfffffc0u;
        o.Store4(i * 32, t.Load4(at));
        o.Store4(i * 32 + 16, uint4(t.Load(at), t.Load(at + 4), t.Load(at + 8), t.Load(at + 12)));
    }";
/// The view: from this dword of the buffer, this many. The buffer goes on behind it.
const FIRST: u32 = 8;
const DWORDS: u32 = 7;

#[test]
fn each_dword_of_a_wide_read_has_its_own_bound() {
    let mut card = Card::new();
    let device = card.device.clone();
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
    let (root, _) = super::host::root_signature(&device, &[table], &[], true).expect("a root signature");
    let code = compute_program(READ);
    let (from, words, _) = card.shared(256);
    let (out, data, _) = card.shared(1024);
    // SAFETY: plain creations and a dispatch on our list, run before anything is let go; the mapped buffers hold
    // what is written and read.
    unsafe {
        (0..64).for_each(|k| words.cast::<u32>().add(k).write_volatile(0x1000 + k as u32));
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        let pso: ID3D12PipelineState = device.CreateComputePipelineState(&desc).expect("a pipeline");
        let views: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 2,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .expect("a heap");
        let at = views.GetCPUDescriptorHandleForHeapStart();
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        device.CreateShaderResourceView(
            &from,
            Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        FirstElement: u64::from(FIRST),
                        NumElements: DWORDS,
                        StructureByteStride: 0,
                        Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                    },
                },
            }),
            at,
        );
        device.CreateUnorderedAccessView(
            &out,
            None::<&ID3D12Resource>,
            Some(&D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV { NumElements: 256, Flags: D3D12_BUFFER_UAV_FLAG_RAW, ..Default::default() },
                },
            }),
            D3D12_CPU_DESCRIPTOR_HANDLE { ptr: at.ptr + step },
        );
        card.list.SetDescriptorHeaps(&[Some(views.clone())]);
        card.list.SetComputeRootSignature(&root);
        card.list.SetPipelineState(&pso);
        card.list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
        card.list.Dispatch(1, 1, 1);
        card.run();
        drop(pso.cast::<ID3D12Object>());
    }
    for i in 0..16u32 {
        for k in 0..4u32 {
            let want = if i < 14 && i + k < DWORDS { 0x1000 + FIRST + i + k } else { 0 };
            let [wide, narrow] = [0, 4].map(|n| word(data, (i * 8 + n + k) as usize));
            assert_eq!((wide, narrow), (want, want), "read {i}, dword {k}");
        }
    }
}
