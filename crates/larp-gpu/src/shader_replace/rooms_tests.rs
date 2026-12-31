//! C3NORT (`docs/topics/ray-tracing-off.md` "Indoors", "Counters"): tests, on the card, of the
//! set without ray tracing's own code for rooms, compiled from `shaders/replace-nort` as
//! `apps/larp/build.rs` compiles it: the wave operations dxc leaves in the counting files, the
//! room's mean light (gi.hlsli `gi_room_put`), the room map and the camera's room
//! (roommap.hlsli), the rooms' openings (openings.hlsli) and cells (roomcells.hlsli), the cascades' constants as
//! b48d48f8304e5bd3 copies them (meter.hlsli), and the two programs restored for them,
//! aab1b3c7248ee5de and b0095eb50222e808, against themselves without `LARP_COUNTS`, which is the
//! translation's own code (shown equal to it, text and compiled program, when the files were made).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::{COUNTS_BYTES, ROOT_CBV_SPACE, SLOT_OPENINGS, SLOT_RT_COUNTS, STATE_BYTES, inputs};
use crate::openings::{Opening, pack};
use crate::ported::testcard::{Card, buffer_desc, word};

/// The folder of the set.
fn set() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort")
}

/// A compute program compiled with the build's flags, `LARP_COUNTS` defined with `counts`, and its
/// listing (dxc `-dumpbin`). `source` may include the set's files.
fn dxc(source: &str, counts: bool) -> (Vec<u8>, String) {
    let exe = std::env::current_exe().expect("the test's path");
    // A folder of its own: tests of one process compile side by side.
    static MADE: AtomicU64 = AtomicU64::new(0);
    let n = MADE.fetch_add(1, Relaxed);
    let dir = exe.parent().expect("its folder").join(format!("c3nort-rooms-test-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("made");
    let (from, to) = (dir.join("rooms.hlsl"), dir.join("rooms.dxil"));
    std::fs::write(&from, source).expect("written");
    let compiler = super::tests::dxc_exe();
    let run = std::process::Command::new(&compiler)
        .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect"])
        .args(if counts { &["-D", "LARP_COUNTS"][..] } else { &[][..] })
        .arg("-I")
        .arg(set())
        .arg(&from)
        .arg("-Fo")
        .arg(&to)
        .output()
        .expect("dxc runs");
    let listed = std::process::Command::new(&compiler).args(["-nologo", "-dumpbin"]).arg(&to).output().expect("dxc runs");
    let code = std::fs::read(&to);
    std::fs::remove_dir_all(&dir).ok();
    assert!(run.status.success(), "dxc: {}", String::from_utf8_lossy(&run.stderr));
    (code.expect("compiled"), String::from_utf8_lossy(&listed.stdout).into_owned())
}

/// A file of the set, compiled.
fn file(hash: &str, counts: bool) -> (Vec<u8>, String) {
    dxc(&std::fs::read_to_string(set().join(format!("{hash}.compute.hlsl"))).expect("the file"), counts)
}

/// Views the rig's heap has room for, and the one a replacement's t241 reads.
const VIEWS: u32 = 64;
const DEPTH: u32 = 40;
/// Those its other inputs read, t240, t243 and t245 to t247, from this one on.
const INPUTS_AT: u32 = 41;
const INPUTS_OF: [u8; 5] = [240, 243, 245, 246, 247];

/// What the set's programs are bound with, as `pipeline::host` lays it out for them: the user
/// data's eight dwords at b0, the tables' lists and the views' shifts (t252, t253 space1), the
/// counters' buffer (u252 space1, in the card's memory, zeroed), a buffer of the test's own
/// programs (u0), the rooms' openings (t244 space1, none until [`Rig::set_openings`]), and the
/// scene's depth (t241 space1, the view at [`DEPTH`]); views read from the heap by index. Every
/// shift is 0. All it makes lives as long as it does.
struct Rig {
    card: Card,
    root: ID3D12RootSignature,
    heap: ID3D12DescriptorHeap,
    counts: ID3D12Resource,
    /// Buffers the CPU maps: the counters' copy back, words for them, the programs' own output,
    /// the tables' lists, the views' shifts, the rooms' openings.
    back: (ID3D12Resource, *mut u8, u64),
    up: (ID3D12Resource, *mut u8, u64),
    out: (ID3D12Resource, *mut u8, u64),
    lists: (ID3D12Resource, *mut u8, u64),
    shifts: (ID3D12Resource, *mut u8, u64),
    openings: (ID3D12Resource, *mut u8, u64),
    keep: Vec<ID3D12Resource>,
}

/// Writes `words` from word `at` of a mapped buffer on.
fn write(data: *mut u8, at: usize, words: &[u32]) {
    for (i, w) in words.iter().enumerate() {
        // SAFETY: the callers' mapped buffers hold the words they write.
        unsafe { data.cast::<u32>().add(at + i).write_volatile(*w) };
    }
}

impl Rig {
    fn new() -> Rig {
        let card = Card::new();
        let device = card.device.clone();
        let view = |kind, register: u32, space: u32| D3D12_ROOT_PARAMETER1 {
            ParameterType: kind,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                    ShaderRegister: register,
                    RegisterSpace: space,
                    Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let depth = crate::pipeline::host::input_range(241);
        let others = INPUTS_OF.map(crate::pipeline::host::input_range);
        let mut params = vec![
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 8 },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            view(D3D12_ROOT_PARAMETER_TYPE_SRV, 252, ROOT_CBV_SPACE),
            view(D3D12_ROOT_PARAMETER_TYPE_SRV, 253, ROOT_CBV_SPACE),
            view(D3D12_ROOT_PARAMETER_TYPE_UAV, u32::from(SLOT_RT_COUNTS), ROOT_CBV_SPACE),
            view(D3D12_ROOT_PARAMETER_TYPE_UAV, 0, 0),
            view(D3D12_ROOT_PARAMETER_TYPE_SRV, u32::from(SLOT_OPENINGS), ROOT_CBV_SPACE),
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER1_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: &depth },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        params.extend(others.iter().map(|range| D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: range },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        }));
        let sampler = |register: u32| D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_POINT,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD: f32::MAX,
            ShaderRegister: register,
            RegisterSpace: 0,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let (root, _) =
            crate::pipeline::host::root_signature(&device, &params, &[sampler(0), sampler(1)], true).expect("a root signature");
        // SAFETY: a plain creation.
        let heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: VIEWS,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        }
        .expect("a view heap");
        let bytes = u64::from(COUNTS_BYTES);
        let mut counts: Option<ID3D12Resource> = None;
        // SAFETY: a plain creation.
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &buffer_desc(u64::from(STATE_BYTES), D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut counts,
            )
        }
        .expect("the counters' buffer");
        let (back, up, out) = (card.shared(bytes), card.shared(bytes), card.shared(bytes));
        let (lists, shifts, openings) = (card.shared(65536), card.shared(65536), card.shared(2048));
        Rig { card, root, heap, counts: counts.expect("a buffer"), back, up, out, lists, shifts, openings, keep: Vec::new() }
    }

    fn pso(&self, code: &[u8]) -> ID3D12PipelineState {
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&self.root) },
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        };
        // SAFETY: a live description.
        unsafe { self.card.device.CreateComputePipelineState(&desc) }.expect("a pipeline")
    }

    /// Runs `times` dispatches of `groups`, each after the one before has ended.
    fn run(&mut self, pso: &ID3D12PipelineState, user: [u32; 8], groups: [u32; 3], times: u32) {
        // SAFETY: an open list; everything it names lives in the rig until it ran.
        unsafe {
            let first = self.heap.GetGPUDescriptorHandleForHeapStart();
            let step = self.card.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let depth = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: first.ptr + u64::from(DEPTH * step) };
            let l = &self.card.list;
            l.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            l.SetComputeRootSignature(&self.root);
            l.SetPipelineState(pso);
            l.SetComputeRoot32BitConstants(0, 8, user.as_ptr().cast(), 0);
            l.SetComputeRootShaderResourceView(1, self.lists.2);
            l.SetComputeRootShaderResourceView(2, self.shifts.2);
            l.SetComputeRootUnorderedAccessView(3, self.counts.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(4, self.out.2);
            l.SetComputeRootShaderResourceView(5, self.openings.2);
            l.SetComputeRootDescriptorTable(6, depth);
            for k in 0..INPUTS_OF.len() as u32 {
                let at = D3D12_GPU_DESCRIPTOR_HANDLE { ptr: first.ptr + u64::from((INPUTS_AT + k) * step) };
                l.SetComputeRootDescriptorTable(7 + k, at);
            }
            for _ in 0..times {
                l.Dispatch(groups[0], groups[1], groups[2]);
                l.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() }]);
            }
        }
        self.card.run();
    }

    /// Puts `words` at byte `at` of the counters' buffer.
    fn set_counts(&mut self, at: u32, words: &[u32]) {
        write(self.up.1, 0, words);
        // SAFETY: an open list, live buffers of COUNTS_BYTES each; the callers' words lie inside.
        unsafe { self.card.list.CopyBufferRegion(&self.counts, u64::from(at), &self.up.0, 0, 4 * words.len() as u64) };
        self.card.run();
    }

    /// The rooms' openings, packed as the layer packs them, the camera at the world's middle.
    fn set_openings(&self, list: &[Opening]) {
        let words: Vec<u32> =
            pack(list, [0.0; 3]).chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        write(self.openings.1, 0, &words);
    }

    /// The counters' buffer as it is now.
    fn counts(&mut self) -> Words {
        // SAFETY: an open list, live buffers of COUNTS_BYTES each.
        unsafe { self.card.list.CopyBufferRegion(&self.back.0, 0, &self.counts, 0, u64::from(COUNTS_BYTES)) };
        self.card.run();
        Words((0..COUNTS_BYTES as usize / 4).map(|k| word(self.back.1, k)).collect())
    }

    fn slot(&self, slot: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        assert!(slot < VIEWS);
        // SAFETY: plain queries of a live device and heap.
        let (first, step) = unsafe {
            (
                self.heap.GetCPUDescriptorHandleForHeapStart(),
                self.card.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV),
            )
        };
        D3D12_CPU_DESCRIPTOR_HANDLE { ptr: first.ptr + slot as usize * step as usize }
    }

    /// Names view `slot` as the one at byte `at` of the table whose user-data dword is `table`.
    fn place(&self, table: u32, at: u32, slot: u32) {
        write(self.lists.1, ((table + at) / 32) as usize, &[slot]);
    }

    /// A buffer of `words` read at `slot`: raw, or typed as the layer's (R32_FLOAT).
    fn buffer_in(&mut self, slot: u32, raw: bool, words: &[u32]) {
        let (buffer, data, _) = self.card.shared(4 * words.len() as u64);
        write(data, 0, words);
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: if raw { DXGI_FORMAT_R32_TYPELESS } else { DXGI_FORMAT_R32_FLOAT },
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    FirstElement: 0,
                    NumElements: words.len() as u32,
                    StructureByteStride: 0,
                    Flags: if raw { D3D12_BUFFER_SRV_FLAG_RAW } else { D3D12_BUFFER_SRV_FLAG_NONE },
                },
            },
        };
        // SAFETY: a slot of the heap and a live buffer of the view's size.
        unsafe { self.card.device.CreateShaderResourceView(&buffer, Some(&desc), self.slot(slot)) };
        self.keep.push(buffer);
    }

    /// A zeroed buffer of `words` words written at `slot`, raw or typed as the layer's; its mapping.
    fn buffer_out(&mut self, slot: u32, raw: bool, words: u32) -> *mut u8 {
        let (buffer, data, _) = self.card.shared(4 * u64::from(words));
        let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: if raw { DXGI_FORMAT_R32_TYPELESS } else { DXGI_FORMAT_R32_FLOAT },
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    FirstElement: 0,
                    NumElements: words,
                    StructureByteStride: 0,
                    CounterOffsetInBytes: 0,
                    Flags: if raw { D3D12_BUFFER_UAV_FLAG_RAW } else { D3D12_BUFFER_UAV_FLAG_NONE },
                },
            },
        };
        // SAFETY: a slot of the heap and a live buffer of the view's size.
        unsafe { self.card.device.CreateUnorderedAccessView(&buffer, None::<&ID3D12Resource>, Some(&desc), self.slot(slot)) };
        self.keep.push(buffer);
        data
    }

    fn texture(&self, size: [u32; 3], format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let mut made: Option<ID3D12Resource> = None;
        let dimension = if size[2] > 1 { D3D12_RESOURCE_DIMENSION_TEXTURE3D } else { D3D12_RESOURCE_DIMENSION_TEXTURE2D };
        // SAFETY: a plain creation.
        unsafe {
            self.card.device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: dimension,
                    Width: u64::from(size[0]),
                    Height: size[1],
                    DepthOrArraySize: size[2] as u16,
                    MipLevels: 1,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Flags: flags,
                    ..Default::default()
                },
                state,
                None,
                &mut made,
            )
        }
        .expect("a texture");
        made.expect("a texture")
    }

    /// A 2D texture of four floats a texel read at `slot` (`array`: as an array of one slice).
    fn texture_in(&mut self, slot: u32, size: [u32; 2], array: bool, texel: impl Fn(u32, u32) -> [f32; 4]) {
        let format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        let texture = self.texture([size[0], size[1], 1], format, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
        let pitch = (16 * size[0]).next_multiple_of(256);
        let (buffer, data, _) = self.card.shared(u64::from(pitch * size[1]));
        for y in 0..size[1] {
            for x in 0..size[0] {
                write(data, (pitch * y / 4 + 4 * x) as usize, &texel(x, y).map(f32::to_bits));
            }
        }
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: if array { D3D12_SRV_DIMENSION_TEXTURE2DARRAY } else { D3D12_SRV_DIMENSION_TEXTURE2D },
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: if array {
                D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_SRV { MipLevels: 1, ArraySize: 1, ..Default::default() },
                }
            } else {
                D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } }
            },
        };
        // SAFETY: a slot of the heap, a live texture and a buffer that holds its rows; an open list.
        unsafe {
            self.card.device.CreateShaderResourceView(&texture, Some(&desc), self.slot(slot));
            self.card.list.CopyTextureRegion(
                &texture_at(&texture),
                0,
                0,
                0,
                &rows_at(&buffer, format, [size[0], size[1], 1], pitch),
                None,
            );
            self.card.list.ResourceBarrier(&[crate::host::transition(
                &texture,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            )]);
        }
        self.card.run();
        self.keep.extend([texture, buffer]);
    }

    /// The null 2D view at `slot`, as an input switched off gets it.
    fn texture_none(&self, slot: u32) {
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() },
            },
        };
        // SAFETY: a slot of the heap; no resource, with a description.
        unsafe { self.card.device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&desc), self.slot(slot)) };
    }

    /// A texture written at `slot`, zeroed: 3D of one float a texel, or 2D of four.
    fn texture_out(&mut self, slot: u32, size: [u32; 3]) -> ID3D12Resource {
        let format = if size[2] > 1 { DXGI_FORMAT_R32_FLOAT } else { DXGI_FORMAT_R32G32B32A32_FLOAT };
        let flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let texture = self.texture(size, format, flags, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        // SAFETY: a slot of the heap and a live texture (its own whole view).
        unsafe { self.card.device.CreateUnorderedAccessView(&texture, None::<&ID3D12Resource>, None, self.slot(slot)) };
        texture
    }

    /// The words of a texture [`Rig::texture_out`] made, x first.
    fn read(&mut self, texture: &ID3D12Resource, size: [u32; 3]) -> Vec<u32> {
        let (format, dwords) =
            if size[2] > 1 { (DXGI_FORMAT_R32_FLOAT, 1) } else { (DXGI_FORMAT_R32G32B32A32_FLOAT, 4) };
        let pitch = (4 * dwords * size[0]).next_multiple_of(256);
        let (buffer, data, _) = self.card.shared(u64::from(pitch * size[1] * size[2]));
        let (written, copied) = (D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
        // SAFETY: an open list, a live texture and a buffer that holds its rows.
        unsafe {
            let l = &self.card.list;
            l.ResourceBarrier(&[crate::host::transition(texture, written, copied)]);
            l.CopyTextureRegion(&rows_at(&buffer, format, size, pitch), 0, 0, 0, &texture_at(texture), None);
            l.ResourceBarrier(&[crate::host::transition(texture, copied, written)]);
        }
        self.card.run();
        let mut words = Vec::new();
        for row in 0..size[1] * size[2] {
            words.extend((0..dwords * size[0]).map(|k| word(data, (pitch * row / 4 + k) as usize)));
        }
        words
    }
}

fn texture_at(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    }
}

fn rows_at(buffer: &ID3D12Resource, format: DXGI_FORMAT, size: [u32; 3], pitch: u32) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: size[0],
                    Height: size[1],
                    Depth: size[2],
                    RowPitch: pitch,
                },
            },
        },
    }
}

/// The counters' buffer's words, read by byte.
struct Words(Vec<u32>);

impl Words {
    fn at(&self, byte: usize) -> u32 {
        self.0[byte / 4]
    }

    fn sum(&self, byte: usize) -> u64 {
        u64::from(self.at(byte)) | (u64::from(self.at(byte + 4)) << 32)
    }

    fn float(&self, byte: usize) -> f32 {
        f32::from_bits(self.at(byte))
    }
}

/// The camera's room's word and the room map (roommap.hlsli).
const CAMERA: u32 = 0x1f8;
const MAP: u32 = 0x800;

/// No counting file of the set has a wave operation left with a constant that says nothing: where
/// a value comes from a branch, dxc may copy a wave operation on it into both sides, each then
/// over the lanes of its own side only. b48d48f8304e5bd3 lost five rays in six that way
/// (`gi_room_put`'s count, run c3nort44in: `waveAllOp(i32 135, i1 false)`; the dxc the play build
/// uses, 1.10.2611, does it, the Windows Kits' 10.0.22621 does not).
#[test]
fn no_wave_operation_of_a_counting_file_is_of_a_constant() {
    let mut seen = Vec::new();
    for e in std::fs::read_dir(set()).expect("the set").flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(hash) = name.strip_suffix(".compute.inputs") else { continue };
        let text = std::fs::read_to_string(e.path()).expect("the file");
        if inputs(&super::tests::in_a_dev_build(&text)).expect("it reads").counts.is_none() {
            continue;
        }
        let (_, listing) = file(hash, true);
        assert!(listing.contains("@main"), "{hash}: no listing");
        let bad: Vec<&str> = listing
            .lines()
            .filter(|l| {
                let counted = l.contains("@dx.op.waveAllOp(i32 135, i1 false") || l.contains("@dx.op.waveAllOp(i32 135, i1 true");
                let summed = l.contains("@dx.op.waveActiveOp.")
                    && ["i32 0", "i64 0", "float 0.000000e+00"].iter().any(|z| l.contains(&format!("(i32 119, {z},")));
                counted || summed
            })
            .collect();
        assert!(bad.is_empty(), "{hash}: {bad:?}");
        seen.push(hash.to_owned());
    }
    // lamps72: the five CS_TraceShadowRays files count (afeea48bbb9913ad no longer); fx78: 559d too
    // (0873 until r97).
    // icroom: InsideGeometryCheck efc24eb5fd16cf7a counts (switch bit 9).
    // r85: the primary probes' InsideGeometryCheck fb351395fc26d2d8 counts (switch bit 13).
    // r86: the shade passes a53a7977fe762268 and 2fe078146e7045ff count (switch bit 10; r87: 2fe0 bit 14; r88: a53a's
    // replacement removed with bit 10).
    // r87: CS_LightMixer_SampleIrradianceCache b957ea3d24638c72 counts (switch bit 11's day gate).
    assert_eq!(seen.len(), 25, "{seen:?}");
}

/// lightshadows.hlsli with `NORT_DISTANT_CASCADE` (the four CS_RTDistantShadowTrace* files): a distant sun ray takes
/// the title's cascades before the march (docs/topics/ray-tracing-off.md "Distant sun shadow from the cascades"). A
/// made-up atlas of four cascades 64 x 64 (half widths 10, 20, 40, 160 m; light straight down) with a caster 40 m up
/// over x 80..160, z -20..20 in cascade 3 and over x -10..10, z 20..30 in cascade 2. 256 rays a point (8 waves, the
/// lanes' points a millimetre apart). Under the casters every ray is shadowed; beside them none; at cascade 3's
/// measure 0.45 (x = 144) the fade lets 1 - 0.25 through by chance; past cascade 3 (x = 200) only the march, which
/// the empty depth buffer leaves lit. With the cascades' gate word off or no atlas: the march alone (out_rays).
/// out_far (shadow77; c3_empty before) counts the rays past cascade 3 beyond 600 m. Then the title's reversed depth
/// (b8 = -0.1, b12 = -1: the sky 0) with a surface 4 m in front of the points (shadow71): past cascade 3 the march shadows every ray (march_hits), in
/// cascade 3 at measure 0.45, 0.39 and (shadow73) 0.31, and in cascade 2 a surface 1 m in front: every ray the cascades
/// leave lit is marched (before shadow73 none at 0.31 or in cascade 2, half at 0.39). shadow73: a ray rising away
/// from the camera (0.6 up, 0.8 away) from 300 m past cascade 3 meets a surface at 700 m in every ray, as the step
/// sweeps 40-60 m of depth (85 of 256 with the 10 m cap); one straight up from 300 m is not shadowed by a surface 100
/// m in front of it. shadow-check73: one rising towards the camera (0.6 up, 0.8 nearer) from 1000 m, behind a surface
/// at 400 m over the whole picture, is not shadowed by it: its points leave the picture at 429 m, 29 m or more behind the
/// surface (past 1 m + 5 %: 22 m), and a step towards the camera sweeps no depth (with |.|: about 92 % of rays). shadow77:
/// from 400 m, a caster 30-40 m along the ray is met by every ray (12 points over 16-100 m; before, about 6 in 10). The
/// counters add up as the .inputs' checks say.
#[test]
fn a_distant_sun_ray_takes_the_title_s_cascades() {
    let source = "cbuffer C : register(b0, space0) { uint4 tables; uint4 more; };\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         ByteAddressBuffer table_lists : register(t252, space1);\n\
         ByteAddressBuffer view_shifts : register(t253, space1);\n\
         uint shifted(uint slot, uint off) { uint s = view_shifts.Load<uint>(min(slot, 2097151u) * 4); uint b = off + s; return b < s ? off : b; }\n\
         ByteAddressBuffer heap_srv_raw(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }\n\
         Texture2D<float4> heap_tex2d(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }\n\
         static const uint HEAP_VIEW_SLOT = 606783u;\n\
         float4 table_cbv(uint e, uint row) { bool placed = (e >> 31u) != 0u; ByteAddressBuffer b = ResourceDescriptorHeap[min(placed ? HEAP_VIEW_SLOT : e, 999999u)]; return asfloat(b.Load4((placed ? (e << 4u) : 0u) + (row << 4u))); }\n\
         #define NORT_DISTANT_CASCADE\n\
         #define NORT_DISTANT_COUNTS_AT 0x1080u\n\
         #include \"lightshadows.hlsli\"\n\
         [WaveSize(32)] [numthreads(32, 1, 1)] void main(uint3 g : SV_GroupID, uint i : SV_GroupIndex) {\n\
           nort_distant_begin(table_lists, tables.y);\n\
           float3 p = float3(asfloat(more.x), asfloat(more.y), asfloat(more.z)) + float3(0.001f * float(i), 0.0f, 0.001f * float(g.x));\n\
           float3 l = (more.w == 1u) ? float3(0.0f, -0.6f, -0.8f) : ((more.w == 2u) ? float3(0.0f, -0.6f, 0.8f) : float3(0.0f, -1.0f, 0.0f));\n\
           RayDesc r = { p - 4096.0f * l, 0.05f, l, 4096.0f - 0.05f };\n\
           NortQuery q;\n\
           q.NortSunMarch(nort_distant_camera(table_lists, tables.y), r);\n\
           uint o;\n\
           if (q.hit) out_words.InterlockedAdd(0, 1u, o);\n\
           nort_distant_flush();\n\
         }\n";
    const TABLE: u32 = 0x1000;
    const CAM: u32 = 1;
    const CB: u32 = 2;
    const AT: usize = 0x1080;
    const ATLAS: u32 = INPUTS_AT; // t240, the first of INPUTS_OF
    let scale = [0.05f32, 0.025, 0.0125, 1.0 / 320.0];
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(source, true).0);
    // The camera: near 0.1, d1 1, M the identity, a picture of 64 x 64 (the march sees nothing: the depth is the sky's).
    let mut cam = vec![0u32; 24];
    cam[2] = 0.1f32.to_bits();
    for k in [4, 8, 12] {
        cam[k] = 1.0f32.to_bits();
    }
    cam[19] = (1.0f32 / 64.0).to_bits();
    cam[20] = (1.0f32 / 64.0).to_bits();
    rig.buffer_in(CAM, true, &cam);
    rig.texture_in(DEPTH, [64, 64], false, |_, _| [0.0; 4]);
    // The cascades' constants (cascade.hlsli): lx (1, 0, 0), ly (0, 0, 1), lz (0, -1, 0); the gate (word 15), word 35
    // (byte 140) the screen's cascades, the scales at word 36 + 4c, the offsets (0, 0, 0.5) at word 52 + 4c.
    let constants = |gate: u32, screen: f32| {
        let mut w = vec![0u32; 164];
        w[0] = 1.0f32.to_bits();
        w[9] = 1.0f32.to_bits();
        w[6] = (-1.0f32).to_bits();
        w[15] = gate;
        w[35] = screen.to_bits();
        for (c, s) in scale.iter().enumerate() {
            w[36 + 4 * c] = s.to_bits();
            w[37 + 4 * c] = s.to_bits();
            w[38 + 4 * c] = 0.001f32.to_bits();
            w[54 + 4 * c] = 0.5f32.to_bits();
        }
        w
    };
    rig.buffer_in(CB, true, &constants(1, 3.0));
    rig.place(TABLE, 128, CAM);
    rig.place(TABLE, 224, DEPTH);
    rig.place(TABLE, 384, CB);
    // The atlas: 64 x 256, cascade c in rows 64c..64c+64; a caster's depth 0.5 - 0.001 x 40, else 1.
    let atlas = |x: u32, y: u32| {
        let c = (y / 64) as usize;
        let tx = (x as f32 + 0.5) / 64.0 - 0.5;
        let ty = ((y % 64) as f32 + 0.5) / 64.0 - 0.5;
        let (wx, wz) = (tx / scale[c], ty / scale[c]);
        let under = (c == 3 && (80.0..160.0).contains(&wx) && wz.abs() < 20.0)
            || (c == 2 && wx.abs() < 10.0 && (20.0..30.0).contains(&wz));
        [if under { 0.46 } else { 1.0 }, 0.0, 0.0, 0.0]
    };
    rig.texture_in(ATLAS, [64, 256], false, &atlas);
    // Rays at a point (with the light straight down, or with `l` 1 at (0, -0.6, -0.8)): their hits and the counters'
    // growth (c2_rays c3_rays out_rays c2_shaded c3_shaded out_shaded out_far march_hits).
    let rays_l = |rig: &mut Rig, p: [f32; 3], l: u32| -> (u32, [u64; 8]) {
        let before = rig.counts();
        write(rig.out.1, 0, &[0]);
        rig.run(&pso, [0, TABLE, 0, 0, p[0].to_bits(), p[1].to_bits(), p[2].to_bits(), l], [8, 1, 1], 1);
        let after = rig.counts();
        (word(rig.out.1, 0), std::array::from_fn(|k| after.sum(AT + 8 * k) - before.sum(AT + 8 * k)))
    };
    let rays = |rig: &mut Rig, p: [f32; 3]| rays_l(rig, p, 0);
    assert_eq!(rays(&mut rig, [100.0, 0.0, 0.0]), (256, [0, 256, 0, 0, 256, 0, 0, 0]), "under cascade 3's caster");
    assert_eq!(rays(&mut rig, [-100.0, 0.0, 0.0]), (0, [0, 256, 0, 0, 0, 0, 0, 0]), "beside it (its texel empty)");
    assert_eq!(rays(&mut rig, [0.0, 0.0, 25.0]), (256, [256, 0, 0, 256, 0, 0, 0, 0]), "under cascade 2's caster");
    assert_eq!(rays(&mut rig, [0.0, 0.0, -25.0]), (0, [256, 0, 0, 0, 0, 0, 0, 0]), "beside it");
    assert_eq!(rays(&mut rig, [200.0, 0.0, 0.0]), (0, [0, 0, 256, 0, 0, 0, 0, 0]), "past cascade 3: the march");
    let (hits, n) = rays(&mut rig, [144.0, 0.0, 0.0]);
    assert!((160..=224).contains(&hits), "cascade 3's fade at 0.45: 0.75 of 256 by chance, {hits}");
    assert_eq!(n, [0, 256, 0, 0, u64::from(hits), 0, 0, 0]);
    // Word 140 (the cascades the title's screen takes) changes nothing here.
    rig.buffer_in(CB, true, &constants(1, 4.0));
    assert_eq!(rays(&mut rig, [100.0, 0.0, 0.0]), (256, [0, 256, 0, 0, 256, 0, 0, 0]));
    // The gate off (the title's word 60, night), then no atlas: the march alone.
    rig.buffer_in(CB, true, &constants(0, 3.0));
    assert_eq!(rays(&mut rig, [100.0, 0.0, 0.0]), (0, [0, 0, 256, 0, 0, 0, 0, 0]));
    rig.buffer_in(CB, true, &constants(1, 3.0));
    rig.texture_none(ATLAS);
    assert_eq!(rays(&mut rig, [100.0, 0.0, 0.0]), (0, [0, 0, 256, 0, 0, 0, 0, 0]));
    // The title's reversed depth (shadow71): b8 = -0.1, b12 = -1, so lin = |b8 / (b12 + 1 - d)| = 0.1 / d; a surface 4 m
    // in front of each point along the view (+z; M the identity), which hides every point of the march upward.
    rig.texture_in(ATLAS, [64, 256], false, &atlas);
    cam[2] = (-0.1f32).to_bits();
    cam[3] = (-1.0f32).to_bits();
    rig.buffer_in(CAM, true, &cam);
    // A surface at distance `at` over the whole picture, then rays at p.
    let wall = |rig: &mut Rig, at: f32, p: [f32; 3], l: u32| {
        rig.texture_in(DEPTH, [64, 64], false, |_, _| [0.1 / at, 0.0, 0.0, 0.0]);
        rays_l(rig, p, l)
    };
    let all = (256, [0, 256, 0, 0, 256, 0, 0, 256]); // cascade 3 lit there (its texel empty), the march's hits
    assert_eq!(wall(&mut rig, 196.0, [0.0, 0.0, 200.0], 0), (256, [0, 0, 256, 0, 0, 256, 0, 256]), "past cascade 3: the march");
    assert_eq!(wall(&mut rig, 140.0, [0.0, 0.0, 144.0], 0), all, "cascade 3 at 0.45");
    assert_eq!(wall(&mut rig, 120.8, [0.0, 0.0, 124.8], 0), all, "cascade 3 at 0.39 (half before shadow73)");
    assert_eq!(wall(&mut rig, 96.0, [0.0, 0.0, 100.0], 0), all, "cascade 3 at 0.31 (none before shadow73)");
    assert_eq!(wall(&mut rig, 14.0, [0.0, 0.0, 15.0], 0), (256, [256, 0, 0, 256, 0, 0, 0, 256]), "cascade 2 (none before)");
    // shadow73: the step's swept depth. Rising away from the camera from 300 m (past cascade 3), the march's points pass
    // 700 m 40-60 m apart in depth: a surface at 700 m is met by every ray (85 of 256 with the 10 m cap).
    assert_eq!(wall(&mut rig, 700.0, [0.0, 0.0, 300.0], 1), (256, [0, 0, 256, 0, 0, 256, 0, 256]), "a deep caster far off");
    // Straight up from 300 m, a surface 100 m in front of every point does not shadow it.
    assert_eq!(wall(&mut rig, 200.0, [0.0, 0.0, 300.0], 0), (0, [0, 0, 256, 0, 0, 0, 0, 0]), "a caster far in front");
    // shadow-check73: rising towards the camera from 1000 m (y <= z until s 714, lin 429), a surface at 400 m: every
    // point lies 29 m or more behind it, past 1 m + 5 % (under 422 m), and its steps sweep no depth away from the camera.
    // shadow77: 1000 m from the camera, past the console's near-scene trace (600 m): out_far.
    assert_eq!(wall(&mut rig, 400.0, [0.0, 0.0, 1000.0], 2), (0, [0, 0, 256, 0, 0, 0, 256, 0]), "a step towards the camera");
    // casc74: a short caster's noon shadow. Straight up from 10 m (cascade 2, its texel empty), a surface 1 m in front
    // only where the ray is 0.31-1.88 m over the ground (rows 26-30: a car's body): every ray meets it with 12 points
    // over the first 16 m; with 32 over 1500 m (3 in the first 12 m) about 69 of 100 did.
    rig.texture_in(DEPTH, [64, 64], false, |_, y| [if (26..=30).contains(&y) { 0.1 / 9.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
    assert_eq!(rays(&mut rig, [0.0, 0.0, 10.0]), (256, [256, 0, 0, 256, 0, 0, 0, 256]), "a car's shadow at noon");
    // shadow77: a far receiver's caster. From 400 m past cascade 3, rising away from the camera, a caster about 10 m deep
    // along the ray 30-40 m from its start (a 512 x 512 picture: rows 242-245, its front 2 m before the ray's point at
    // 30 m, the sky elsewhere; hidden points 29.6-39.3 m): with 20 points over 16-1500 m it lies between two of them for
    // about 4 rays in 10 (jitter 0.51-0.92: points at 16 + 1484 ((k + j) / 20)^2); with 12 points over 16-100 m (a quarter of 400 m, 7 m apart) none.
    cam[19] = (1.0f32 / 512.0).to_bits();
    cam[20] = (1.0f32 / 512.0).to_bits();
    rig.buffer_in(CAM, true, &cam);
    let front = 400.0 + 0.8 * 30.0 - 2.0;
    rig.texture_in(DEPTH, [512, 512], false, |_, y| [if (242..=245).contains(&y) { 0.1 / front } else { 0.0 }, 0.0, 0.0, 0.0]);
    assert_eq!(rays_l(&mut rig, [0.0, 0.0, 400.0], 1), (256, [0, 0, 256, 0, 0, 256, 0, 256]), "a far receiver's caster");
}

/// siblings75 (docs/topics/ray-tracing-off.md "Distant sun shadow from the cascades"): who draws the screen's sun
/// shadow. lightshadows.hlsli `nort_distant_lists`, as the three counting CS_RTDistantShadowTrace* files call it after
/// their rays: the title's 25 tile lists (table B +0x40: each list's first place and its tiles, the first places the
/// sum of the counts before, as 1b665832ef2a0ca6 makes them) are added once a frame, by thread 0 of group 0 of the
/// counting program (lists 18, 19, 21) of the lowest non-empty of them, its own list at table B +0x160's word 0: frames,
/// tiles (list 16's first place), lists 0 (CS_ShadowRenderTiledCascades), 1 (Misc), 2 (CascadesCB), 3 (MiscCB), 4-15
/// and 18-21. Two groups of 32 threads a dispatch: one add a frame; none from list 19 while list 18 has tiles, none
/// from a part of the dispatch after its first group; list 21's adds where 18 and 19 are empty. Before siblings75 no
/// distant program read the lists (no `nort_distant_lists`: the file does not compile).
#[test]
fn the_title_s_tile_lists_are_counted_once_a_frame() {
    let source = "cbuffer C : register(b0, space0) { uint4 tables; uint4 more; };\n\
         ByteAddressBuffer table_lists : register(t252, space1);\n\
         ByteAddressBuffer view_shifts : register(t253, space1);\n\
         uint shifted(uint slot, uint off) { uint s = view_shifts.Load<uint>(min(slot, 2097151u) * 4); uint b = off + s; return b < s ? off : b; }\n\
         ByteAddressBuffer heap_srv_raw(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }\n\
         Texture2D<float4> heap_tex2d(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }\n\
         static const uint HEAP_VIEW_SLOT = 606783u;\n\
         float4 table_cbv(uint e, uint row) { bool placed = (e >> 31u) != 0u; ByteAddressBuffer b = ResourceDescriptorHeap[min(placed ? HEAP_VIEW_SLOT : e, 999999u)]; return asfloat(b.Load4((placed ? (e << 4u) : 0u) + (row << 4u))); }\n\
         #define NORT_DISTANT_CASCADE\n\
         #define NORT_DISTANT_COUNTS_AT 0x1080u\n\
         #define NORT_DISTANT_LISTS_AT 0x1100u\n\
         #include \"lightshadows.hlsli\"\n\
         [WaveSize(32)] [numthreads(32, 1, 1)] void main(uint3 g : SV_GroupID, uint i : SV_GroupIndex) {\n\
           nort_distant_lists(table_lists, tables.y, g.x + tables.w, i);\n\
         }\n";
    const TABLE: u32 = 0x1000;
    const LISTS: u32 = 3;
    const OWN: u32 = 4;
    const AT: usize = 0x1100;
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(source, true).0);
    rig.place(TABLE, 64, LISTS);
    rig.place(TABLE, 352, OWN);
    // The lists as 1b66 leaves them: (first place, tiles) each, the first places the sum of the tiles before.
    let lists = |rig: &mut Rig, tiles: [u32; 25]| {
        let mut words = Vec::new();
        let mut at = 0u32;
        for n in tiles {
            words.extend([at, n]);
            at += n;
        }
        rig.buffer_in(LISTS, true, &words);
    };
    // A frame: 0 on Cascades, 30 Misc, 500 CascadesCB, 12 MiscCB, 7 + 3 + 2 on lists 4, 6, 9 (554 tiles); distant 40,
    // 100, 0, 5 on lists 18-21.
    let mut frame = [0u32; 25];
    for (k, n) in [(1, 30), (2, 500), (3, 12), (4, 7), (6, 3), (9, 2), (18, 40), (19, 100), (21, 5)] {
        frame[k] = n;
    }
    let one = [1u64, 554, 0, 30, 500, 12, 12, 145];
    // Runs the program of list `own` (two groups, the part's first group `first`): the sums' growth.
    let run = |rig: &mut Rig, own: u32, first: u32| -> [u64; 8] {
        rig.buffer_in(OWN, true, &[own, 0, 0, 0]);
        let before = rig.counts();
        rig.run(&pso, [0, TABLE, 0, first, 0, 0, 0, 0], [2, 1, 1], 1);
        let after = rig.counts();
        std::array::from_fn(|k| after.sum(AT + 8 * k) - before.sum(AT + 8 * k))
    };
    lists(&mut rig, frame);
    assert_eq!(run(&mut rig, 19, 0), [0; 8], "list 18 has tiles: 1782 counts the frame, a1b20 not");
    assert_eq!(run(&mut rig, 21, 0), [0; 8], "nor e8c9");
    assert_eq!(run(&mut rig, 18, 0), one, "1782: once, by one thread of two groups");
    assert_eq!(run(&mut rig, 18, 1), [0; 8], "a later part of the dispatch");
    frame[18] = 0;
    lists(&mut rig, frame);
    let mut once = one;
    once[7] = 105;
    assert_eq!(run(&mut rig, 19, 0), once, "list 18 empty: a1b20");
    frame[19] = 0;
    lists(&mut rig, frame);
    once[7] = 5;
    assert_eq!(run(&mut rig, 21, 0), once, "lists 18 and 19 empty: e8c9");
    // The checks of the .inputs: the parts within the title's sum, the distant tiles within it.
    assert_eq!(once[2..7].iter().sum::<u64>(), once[1]);
    assert!(once[7] <= once[1]);
}

/// lightshadows.hlsli's march for a local light's ray (lamps72, docs/topics/ray-tracing-off.md "The programs and their
/// stand-ins"), as the five CS_TraceShadowRays files call it: the title's ray from a point 2 cm off its surface to the light, ending there.
/// The title's reversed depth (b8 = -0.1, b12 = -1), M the identity, 64 x 64 pixels. A wall at 10 m behind a box (its
/// front at 7.3 m over x -1..0): a point of the wall lit from beside the box gets its shadow, lit from the other side
/// none. A floor 1.5 m under the camera ending at a wall at 9 m: a lamp over it leaves it lit; a lamp 0.3 m over it,
/// whose ray grazes the floor, too (at 64 pixels the floor's own depth hides the first points; without the receiver's
/// plane every ray was a hit within a pixel of its origin; self_kept counts them); a lamp before the wall is not
/// shadowed by it, one behind it is. 32 rays a case; the sums (rays marched camera_off hits left self_kept
/// hits_at_origin far_rays) as the .inputs' checks say. Before lamps72 the march never ran: every ray a miss.
#[test]
fn a_lamp_s_ray_is_shadowed_by_what_stands_between_only() {
    let source = "cbuffer C : register(b0, space0) { uint4 a; uint4 b; };\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         ByteAddressBuffer table_lists : register(t252, space1);\n\
         SamplerState s0 : register(s0, space0);\n\
         #define NORT_SHADOW_RAYS\n\
         #define NORT_LIGHT_COUNTS_AT 0x1140u\n\
         #include \"lightshadows.hlsli\"\n\
         [WaveSize(32)] [numthreads(32, 1, 1)] void main(uint i : SV_GroupIndex) {\n\
           float3 o = float3(asfloat(a.z) + 0.001f * float(i), asfloat(a.w), asfloat(b.x));\n\
           float3 v = asfloat(b.yzw) - o;\n\
           float tmax = length(v);\n\
           ShadowRaysPass p = (ShadowRaysPass)0;\n\
           ShadowRaysHit h = shadow_rays_trace(nort_shadow_rays_camera(table_lists, a.xy), o, 0.001f, v / tmax, tmax, p, s0);\n\
           uint w;\n\
           if (h.hit) out_words.InterlockedAdd(0, 1u, w);\n\
           nort_light_flush();\n\
         }\n";
    const TABLE: u32 = 0x1000;
    const CAM: u32 = 1;
    const AT: usize = 0x1140;
    fn wall_box(nx: f32, ny: f32) -> f32 {
        if (-1.0..=0.0).contains(&(nx * 7.3)) && (-1.0..=1.0).contains(&(ny * 7.3)) { 7.3 } else { 10.0 }
    }
    fn floor_wall(_nx: f32, ny: f32) -> f32 {
        if ny < 0.0 && -1.5 / ny < 9.0 { -1.5 / ny } else { 9.0 }
    }
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(source, true).0);
    let mut cam = vec![0u32; 24];
    cam[2] = (-0.1f32).to_bits();
    cam[3] = (-1.0f32).to_bits();
    for k in [4, 8, 12] {
        cam[k] = 1.0f32.to_bits();
    }
    cam[19] = (1.0f32 / 64.0).to_bits();
    cam[20] = (1.0f32 / 64.0).to_bits();
    rig.buffer_in(CAM, true, &cam);
    rig.place(TABLE, 192, CAM);
    rig.place(TABLE, 3968, DEPTH);
    // Each pixel's depth 0.1 / its distance (lin = |b8 / (b12 + 1 - d)|), the point the view (nx, ny, 1) times it.
    let scene = |rig: &mut Rig, at: fn(f32, f32) -> f32| {
        rig.texture_in(DEPTH, [64, 64], false, |x, y| {
            let (nx, ny) = (2.0 * (x as f32 + 0.5) / 64.0 - 1.0, 1.0 - 2.0 * (y as f32 + 0.5) / 64.0);
            [0.1 / at(nx, ny), 0.0, 0.0, 0.0]
        });
    };
    let rays = |rig: &mut Rig, o: [f32; 3], light: [f32; 3]| -> (u32, [u64; 8]) {
        let before = rig.counts();
        write(rig.out.1, 0, &[0]);
        let f = |v: f32| v.to_bits();
        rig.run(&pso, [TABLE, TABLE, f(o[0]), f(o[1]), f(o[2]), f(light[0]), f(light[1]), f(light[2])], [1, 1, 1], 1);
        let after = rig.counts();
        (word(rig.out.1, 0), std::array::from_fn(|k| after.sum(AT + 8 * k) - before.sum(AT + 8 * k)))
    };
    scene(&mut rig, wall_box);
    assert_eq!(rays(&mut rig, [2.0, 0.0, 9.98], [-3.0, 0.0, 5.0]), (32, [32, 32, 0, 32, 0, 0, 0, 0]), "the box between");
    assert_eq!(rays(&mut rig, [2.0, 0.0, 9.98], [3.0, 0.0, 5.0]), (0, [32, 32, 0, 0, 0, 0, 0, 0]), "nothing between");
    scene(&mut rig, floor_wall);
    assert_eq!(rays(&mut rig, [0.0, -1.48, 6.0], [0.0, 1.0, 4.0]), (0, [32, 32, 0, 0, 0, 0, 0, 0]), "a lamp over the floor");
    let (hits, n) = rays(&mut rig, [0.0, -1.48, 6.0], [0.0, -1.2, 2.0]);
    assert_eq!((hits, n[0], n[1], n[3], n[6]), (0, 32, 32, 0, 0), "a lamp 0.3 m over the floor: {n:?}");
    assert!(n[5] > 0, "the receiver's plane left out points the floor's own depth hid: {n:?}");
    assert_eq!(rays(&mut rig, [0.0, -1.48, 6.0], [0.0, 0.0, 8.7]), (0, [32, 32, 0, 0, 0, 0, 0, 0]), "a lamp before the wall");
    assert_eq!(rays(&mut rig, [0.0, -1.48, 6.0], [0.0, 0.0, 11.0]), (32, [32, 32, 0, 32, 0, 0, 0, 0]), "a lamp behind it");
}

/// gi.hlsli's `gi_room_put`: rays put by lanes that are never a wave's first. Every ray put is in
/// a step or waits for the next one, also with many waves at once; the mean is their light; and
/// light 25 times darker is reached to 15 % in the steps its share of 0.25 says (19 whole ones).
#[test]
fn the_room_s_mean_keeps_every_ray_put() {
    let source = "cbuffer C : register(b0, space0) { uint light; uint3 none; uint4 more; };\n\
         ByteAddressBuffer table_lists : register(t252, space1);\n\
         ByteAddressBuffer view_shifts : register(t253, space1);\n\
         ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }\n\
         Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }\n\
         #define GI_COUNTS_AT 0u\n\
         #include \"gi.hlsli\"\n\
         [WaveSize(32)] [numthreads(32, 1, 1)] void main() {\n\
           bool put = false;\n\
           float3 l = float3(0.0f, 0.0f, 0.0f);\n\
           [branch] if ((WaveGetLaneIndex() & 1u) != 0u) { put = true; l = asfloat(light).xxx; }\n\
           gi_room_put(put, l);\n\
         }\n";
    let (code, _) = dxc(source, true);
    let user = |light: f32| [light.to_bits(), 0, 0, 0, 0, 0, 0, 0];
    // room_steps, the rays the steps took (40 bytes on: a file without GI_ROOMS, as this one, adds them; b48d keeps its
    // day_kept_off there), the rays waiting.
    let state = |w: &Words| (w.sum(0xd0), w.sum(0xf8), u64::from(w.at(0x1c8)));

    let mut rig = Rig::new();
    let pso = rig.pso(&code);
    rig.run(&pso, user(0.25), [3000, 1, 1], 1);
    let (steps, taken, waiting) = state(&rig.counts());
    assert_eq!(taken + waiting, 3000 * 16, "many waves at once: {steps} steps took {taken}, {waiting} wait");
    // All of them may be in flight before the first step takes them: one step is right too.
    assert!(steps >= 1, "{steps} steps");

    // Few waves at once, as the rays of a frame come: the mean is exact enough to judge.
    let mut rig = Rig::new();
    let pso = rig.pso(&code);
    rig.run(&pso, user(0.25), [4, 1, 1], 1250);
    let w = rig.counts();
    let (steps, taken, waiting) = state(&w);
    assert_eq!(taken + waiting, 1250 * 64, "{steps} steps took {taken}, {waiting} wait");
    assert_eq!(steps, 5, "one of 2000 rays, then one every 16000");
    let mean = [w.float(0x1e0), w.float(0x1e4), w.float(0x1e8)];
    assert!(mean.iter().all(|m| (m - 0.25).abs() < 0.0075), "{mean:?}");

    rig.run(&pso, user(0.01), [4, 1, 1], 5000);
    let w = rig.counts();
    let (after, taken, waiting) = state(&w);
    assert_eq!(taken + waiting, (1250 + 5000) * 64);
    assert!((24..=25).contains(&after), "20 steps more: {after}");
    let mean = w.float(0x1e0);
    assert!((0.0095..0.0115).contains(&mean), "{mean} after {} steps", after - steps);
}

/// roommap.hlsli: a tile set and cleared, at the corners and in the middle, its neighbours left as
/// they are; a surface of neither room nor outside changes nothing; each change counted (refl77, `map_flips`); the
/// camera's room as b0095eb50222e808 stores it, and the share that decides before it has.
#[test]
fn the_room_map_and_the_camera_s_room_are_kept() {
    let source = "cbuffer C : register(b0, space0) { uint op; uint a; uint b; uint at; float2 uv; uint2 none; };\n\
         RWByteAddressBuffer o : register(u0, space0);\n\
         #include \"roommap.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {\n\
           if (op == 0u) { roommap_put(uv, a != 0u, b != 0u); }\n\
           if (op == 1u) { o.Store(at, roommap_get(uv) ? 1u : 2u); }\n\
           if (op == 2u) { camera_room_put(a, b != 0u); }\n\
           if (op == 3u) { bool known; bool inside = camera_in_room(known); o.Store(at, 4u | (inside ? 1u : 0u) | (known ? 2u : 0u)); }\n\
         }\n";
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(source, true).0);
    let put = |rig: &mut Rig, uv: [f32; 2], room: bool, outside: bool| {
        rig.run(&pso, [0, u32::from(room), u32::from(outside), 0, uv[0].to_bits(), uv[1].to_bits(), 0, 0], [1, 1, 1], 1);
    };
    let get = |rig: &mut Rig, uv: [f32; 2]| {
        rig.run(&pso, [1, 0, 0, 0, uv[0].to_bits(), uv[1].to_bits(), 0, 0], [1, 1, 1], 1);
        match word(rig.out.1, 0) {
            1 => true,
            2 => false,
            w => panic!("{w}"),
        }
    };
    let tiles = [([0.001, 0.001], (0, 0)), ([0.999, 0.001], (127, 0)), ([0.001, 0.999], (0, 63)), ([0.999, 0.999], (127, 63)), ([0.5, 0.5], (64, 32))];
    for (uv, (x, y)) in tiles {
        assert!(!get(&mut rig, uv), "{uv:?} clear at first");
        put(&mut rig, uv, true, false);
        assert!(get(&mut rig, uv), "{uv:?} set");
        let w = rig.counts();
        let map: Vec<(usize, u32)> = w.0[MAP as usize / 4..0xc00 / 4].iter().copied().enumerate().filter(|(_, w)| *w != 0).collect();
        assert_eq!(map, [(y * 4 + x / 32, 1 << (x % 32))], "{uv:?}: that tile alone");
        put(&mut rig, uv, false, false);
        assert!(get(&mut rig, uv), "{uv:?}: a surface of neither leaves it");
        put(&mut rig, uv, true, false);
        put(&mut rig, uv, false, true);
        assert!(!get(&mut rig, uv), "{uv:?} cleared");
    }
    for off in [[-0.01, 0.5], [1.0, 0.5], [0.5, 1.0], [0.5, -0.01]] {
        put(&mut rig, off, true, false);
    }
    assert!(rig.counts().0[MAP as usize / 4..0xc00 / 4].iter().all(|w| *w == 0), "off the picture: nothing");
    // refl77: each change of a tile's bit is counted at 0x138 (06bb's `map_flips`), a put that finds it as it is not:
    // set and cleared at five tiles, a second room's put and the neither and off the picture puts nothing. Fails before
    // refl77 (no count).
    let flips = |rig: &mut Rig| {
        let w = rig.counts();
        u64::from(w.0[0x138 / 4]) | (u64::from(w.0[0x138 / 4 + 1]) << 32)
    };
    assert_eq!(flips(&mut rig), 10, "two changes at each of five tiles");
    put(&mut rig, [0.5, 0.5], false, true);
    assert_eq!(flips(&mut rig), 10, "cleared again: no change");

    // (inside, known)
    let camera = |rig: &mut Rig| {
        rig.run(&pso, [3, 0, 0, 0, 0, 0, 0, 0], [1, 1, 1], 1);
        let w = word(rig.out.1, 0);
        assert_eq!(w & !3, 4);
        (w & 1 != 0, w & 2 != 0)
    };
    assert_eq!(camera(&mut rig), (false, false), "nothing stored, no share");
    rig.set_counts(0x1f4, &[1.4f32.to_bits()]);
    assert_eq!(camera(&mut rig), (false, false), "a share of 0.4");
    rig.set_counts(0x1f4, &[1.6f32.to_bits()]);
    assert_eq!(camera(&mut rig), (true, false), "a share of 0.6");
    for (room, inside, stored) in [(8191, false, 0x8000_1fff), (u32::MAX, false, 0x8000_1fff), (5, true, 0xc000_0005), (8191, true, 0xc000_1fff), (8190, true, 0xc000_1ffe)] {
        rig.run(&pso, [2, room, u32::from(inside), 0, 0, 0, 0, 0], [1, 1, 1], 1);
        assert_eq!(rig.counts().at(CAMERA as usize), stored);
        assert_eq!(camera(&mut rig), (inside, true), "room {room}, inside {inside}: the title's word, not the share");
    }
}

/// What gi.hlsli needs of the file that includes it.
const BEFORE_GI: &str = "ByteAddressBuffer table_lists : register(t252, space1);\n\
     ByteAddressBuffer view_shifts : register(t253, space1);\n\
     ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }\n\
     Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }\n\
     #define GI_COUNTS_AT 0u\n\
     #include \"gi.hlsli\"\n\
     #define NORT_PORTAL_NEAR 0.5f\n";

/// openings.hlsli over the layer's own packing: which rays go out through an opening of their room,
/// which rays of a frame go into the room, what the camera sees at an opening from either side of it,
/// and the share an opening lets through, kept apart by place and begun again with another tag.
#[test]
fn a_room_s_openings_let_its_rays_out() {
    let b48d = std::fs::read_to_string(set().join("b48d48f8304e5bd3.compute.hlsl")).expect("the file");
    assert!(b48d.contains("#define NORT_PORTAL_NEAR 0.5f"), "as below");
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint room; float ox; float oy; float oz; float ax; float ay; float az; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           float3 o = float3(ox, oy, oz);\n\
           float3 d = float3(ax, ay, az);\n\
           if (op == 0u) {{ NortOpening r = nort_opening_hit(room, o, d); out_words.Store4(0, uint4(asuint(r.t), r.place, r.tag, asuint(r.n.x))); }}\n\
           if (op == 1u) {{ out_words.Store(0, nort_frame_in(o, d) ? 1u : 2u); }}\n\
           if (op == 2u) {{ nort_open_put(room & 0xffu, room >> 8u, ax != 0.0f); }}\n\
           if (op == 3u) {{ out_words.Store(0, asuint(nort_open_get(room & 0xffu, room >> 8u))); }}\n\
           if (op == 4u) {{\n\
             GiCtx c = (GiCtx)0;\n\
             c.valid = true;\n\
             c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
             c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
             c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
             c.c8 = 1.0f;\n\
             c.dims = float2(16.0f, 16.0f);\n\
             c.dtex = uint2(16u, 16u);\n\
             out_words.Store(0, 4u | nort_opening_seen(c, o, d));\n\
           }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let user = |op: u32, room: u32, o: [f32; 3], d: [f32; 3]| {
        [op, room, o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), d[0].to_bits(), d[1].to_bits(), d[2].to_bits()]
    };

    // 2 m by 1 m, 3 m away along x, its outside beyond it; another of the same room 3 m behind it.
    let window = |x: f32, place: u32, tag: u32| Opening {
        corner: [x, -1.0, -0.5],
        edges: [[0.0, 2.0, 0.0], [0.0, 0.0, 1.0]],
        room: 0x1a3,
        place,
        tag,
    };
    let hit = |rig: &mut Rig, room: u32, o: [f32; 3], d: [f32; 3]| {
        rig.run(&pso, user(0, room, o, d), [1, 1, 1], 1);
        (f32::from_bits(word(rig.out.1, 0)), word(rig.out.1, 1), word(rig.out.1, 2), f32::from_bits(word(rig.out.1, 3)))
    };
    let (none, out, back) = ((0.0, 0, 0, 0.0), [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    assert_eq!(hit(&mut rig, 0x1a3, [0.0; 3], out), none, "no openings");
    rig.set_openings(&[window(6.0, 9, 2), window(3.0, 7, 5)]);
    let (t, place, tag, n) = hit(&mut rig, 0x1a3, [0.0; 3], out);
    assert!((t - 3.0).abs() < 1e-4, "{t}");
    assert_eq!((place, tag, n), (7, 5, 2.0), "the nearer one");
    let slant = [0.95, 0.3, 0.0872].map(|v: f32| v / (0.95f32 * 0.95 + 0.3 * 0.3 + 0.0872 * 0.0872).sqrt());
    assert_eq!(hit(&mut rig, 0x1a3, [0.0; 3], slant).1, 7, "through it at a slant (0.95 m to the side of 1)");
    rig.set_openings(&[window(3.0, 7, 5)]);
    let beside = [0.928_477, 0.371_391, 0.0]; // 1.2 m to the side
    assert_eq!(hit(&mut rig, 0x1a3, [0.0; 3], beside), none, "beside it");
    assert_eq!(hit(&mut rig, 0x1a3, [0.0; 3], back), none, "away from it");
    assert_eq!(hit(&mut rig, 0x1a4, [0.0; 3], out), none, "another room's");
    assert_eq!(hit(&mut rig, 0x1a3, [3.2, 0.0, 0.0], back), none, "from outside its plane inward");
    assert_eq!(hit(&mut rig, 0x1a3, [3.2, 0.0, 0.0], out), none, "from outside its plane outward");
    assert_eq!(hit(&mut rig, 0x1a3, [5.0, 0.0, 0.0], back), none, "from a surface of the room 2 m beyond its plane, inward");

    let goes_in = |rig: &mut Rig, o: [f32; 3], d: [f32; 3]| {
        rig.run(&pso, user(1, 0, o, d), [1, 1, 1], 1);
        match word(rig.out.1, 0) {
            1 => true,
            2 => false,
            w => panic!("{w}"),
        }
    };
    assert!(goes_in(&mut rig, [3.0, 1.1, 0.0], back), "a frame 0.1 m beside the edge, into the room");
    assert!(!goes_in(&mut rig, [3.0, 1.1, 0.0], out), "out of it");
    assert!(!goes_in(&mut rig, [4.0, 1.1, 0.0], back), "1 m off the plane");
    assert!(!goes_in(&mut rig, [3.0, 1.7, 0.0], back), "0.7 m beside the edge");

    // What the camera sees, looking along z at an opening 3 m away: its room on the camera's side,
    // then beyond the opening (the camera in the street). The depth is one over the distance.
    let seen = |rig: &mut Rig, surface: f32, p: [f32; 3], n: [f32; 3]| {
        let depth = if surface.is_finite() { 1.0 / surface } else { 0.0 };
        rig.texture_in(DEPTH, [16, 16], false, |_, _| [depth, 0.0, 0.0, 0.0]);
        rig.run(&pso, user(4, 0, p, n), [1, 1, 1], 1);
        match word(rig.out.1, 0) {
            w @ 4..=6 => w - 4,
            w => panic!("{w}"),
        }
    };
    for (from, n) in [("its room", [0.0, 0.0, 2.0]), ("outside", [0.0, 0.0, -2.0])] {
        for (surface, want) in [(1.5, 0), (2.3, 0), (2.7, 1), (3.0, 1), (3.3, 1), (3.8, 2), (9.0, 2), (f32::INFINITY, 2)] {
            assert_eq!(seen(&mut rig, surface, [0.0, 0.0, 3.0], n), want, "from {from}, a surface {surface} m away");
        }
        assert_eq!(seen(&mut rig, 9.0, [4.0, 0.0, 3.0], n), 0, "from {from}, off the screen");
        assert_eq!(seen(&mut rig, 9.0, [0.0, 0.0, -3.0], n), 0, "from {from}, behind the camera");
    }

    // The shares: a hundred rays at a time, all open or all shut.
    let put = |rig: &mut Rig, place: u32, tag: u32, open: bool, hundreds: u32| {
        rig.run(&pso, user(2, place | tag << 8, [0.0; 3], [f32::from(u8::from(open)), 0.0, 0.0]), [100, 1, 1], hundreds);
    };
    let share = |rig: &mut Rig, place: u32, tag: u32| {
        rig.run(&pso, user(3, place | tag << 8, [0.0; 3], [0.0; 3]), [1, 1, 1], 1);
        f32::from_bits(word(rig.out.1, 0))
    };
    assert_eq!(share(&mut rig, 7, 5), 0.5, "never seen");
    put(&mut rig, 7, 5, true, 100);
    let open = share(&mut rig, 7, 5);
    assert!(open > 0.9 && open <= 1.0, "{open}");
    assert_eq!(share(&mut rig, 7, 6), 0.5, "another portal's place now");
    assert_eq!(share(&mut rig, 8, 5), 0.5, "another place");
    put(&mut rig, 8, 5, false, 10);
    assert!(share(&mut rig, 8, 5) < 0.2);
    assert_eq!(share(&mut rig, 7, 5), open, "left as it was");
    put(&mut rig, 7, 5, false, 100);
    let shut = share(&mut rig, 7, 5);
    assert!((0.0..0.1).contains(&shut), "{shut}");
    // Ten thousand at once, on a place already its portal's: the last of them halves all that came
    // with it (10,100 to 5,050 if none did before), both halves alike; the next ray halves again.
    put(&mut rig, 9, 3, true, 1);
    let halves = |rig: &mut Rig| {
        let w = rig.counts();
        (w.at(0x348) & 0xffff, w.at(0x348) >> 16)
    };
    rig.run(&pso, user(2, 9 | 3 << 8, [0.0; 3], [1.0, 0.0, 0.0]), [10_000, 1, 1], 1);
    let (rays, through) = halves(&mut rig);
    assert!((2048..=5050).contains(&rays) && through == rays, "{through} of {rays}");
    rig.run(&pso, user(2, 9 | 3 << 8, [0.0; 3], [1.0, 0.0, 0.0]), [1, 1, 1], 1);
    let (rays, through) = halves(&mut rig);
    assert!((2048..4096).contains(&rays) && through == rays, "{through} of {rays} after one more");
    let w = rig.counts();
    // Nothing beside the three places was touched.
    let touched: Vec<usize> = (0..COUNTS_BYTES as usize / 4).filter(|&k| w.0[k] != 0).map(|k| 4 * k).collect();
    assert_eq!(touched, [0x338, 0x33c, 0x340, 0x344, 0x348, 0x34c]);
}

/// A day ray's light is looked up beyond its opening (openings.hlsli `nort_beyond`, b48d's own `nort_probe_cell`): none
/// of the eight primary probes around the point stands on the room's side of the plane, however it lies to the grid,
/// while around the pixel some or all do; only while the outside is bright (roomcells.hlsli `rc_day_share`); and where
/// the probes there gave nothing, the title's second try looks at the pixel plus one half-cell step (`nort_again`), else
/// 1.73 half cells on along the ray as the title does.
#[test]
fn a_day_ray_looks_beyond_its_opening() {
    let b48d = std::fs::read_to_string(set().join("b48d48f8304e5bd3.compute.hlsl")).expect("the file");
    // The second try is wired in once, with the pixel's point and the title's step, and a ray is moved in one place.
    assert_eq!(b48d.matches("nort_again(nort_moved, float3(_460, _464, _448), nort_from, float3(_1524, _1528, _1532));").count(), 1);
    assert_eq!(b48d.matches("nort_moved = true;").count(), 1);
    let (from, to) = ("float3 nort_probe_cell(", "// Where the title's code below looks");
    let own = &b48d[b48d.find(from).expect("the cell")..b48d.find(to).expect("the lookup's point")];
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint room; float ox; float oy; float oz; float ax; float ay; float az; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         #include \"roomcells.hlsli\"\n\
         {own}\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           float3 o = float3(ox, oy, oz);\n\
           float3 d = float3(ax, ay, az);\n\
           if (op == 0u) {{\n\
             NortOpening r = nort_opening_hit(room, o, d);\n\
             float3 cell = nort_probe_cell(0x1000u, o + d * r.t);\n\
             out_words.Store4(0, asuint(float4(nort_beyond(r, o, d, cell), r.t)));\n\
             out_words.Store3(16, asuint(cell));\n\
           }}\n\
           if (op == 1u) {{ out_words.Store(0, asuint(rc_day_share(ox))); }}\n\
           if (op == 2u) {{ out_words.Store3(0, asuint(nort_again(room != 0u, o, float3(5.0f, 0.0f, 2.25f), d))); }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    // The grid's constants as the title's lookup reads them: two levels of 16 x 16 x 8 cells around (1, -1, 0.5), the
    // finest of 2 m (1.5 m up), the next twice that.
    const MIDDLE: [f32; 3] = [1.0, -1.0, 0.5];
    const HALF: [f32; 3] = [16.0, 16.0, 6.0];
    const N: [f32; 3] = [16.0, 16.0, 8.0];
    let mut grid = vec![0u32; 512];
    (grid[1032 / 4], grid[1036 / 4], grid[1836 / 4]) = (16, 8, 2);
    for l in 0..2 {
        let (at, k) = (4 * l, (1 << l) as f32);
        for a in 0..3 {
            grid[1040 / 4 + at + a] = MIDDLE[a].to_bits();
            grid[1200 / 4 + at + a] = (-MIDDLE[a] / (k * HALF[a])).to_bits();
        }
        grid[1052 / 4 + at] = (k * HALF[0]).to_bits();
        grid[1132 / 4 + at] = (k * HALF[2]).to_bits();
        grid[1212 / 4 + at] = (1.0 / (k * HALF[0])).to_bits();
        grid[1292 / 4 + at] = (1.0 / (k * HALF[2])).to_bits();
    }
    rig.buffer_in(1, true, &grid);
    rig.place(0x1000, 896, 1);

    // The eight probes around a point in level `l`: how far the nearest to the room stands beyond the plane.
    let nearest = |p: [f32; 3], l: i32, corner: [f32; 3], n: [f32; 3]| {
        let cell: Vec<f32> = (0..3).map(|a| 2.0 * (1 << l) as f32 * HALF[a] / N[a]).collect();
        let low: Vec<f32> = (0..3).map(|a| MIDDLE[a] - (1 << l) as f32 * HALF[a]).collect();
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        (0..8usize)
            .map(|c| {
                (0..3)
                    .map(|a| {
                        let base = ((p[a] - low[a]) / cell[a] - 0.5).floor();
                        let q = low[a] + cell[a] * (base + 0.5 + (c >> a & 1) as f32);
                        (q - corner[a]) * n[a] / length
                    })
                    .sum::<f32>()
            })
            .fold(f32::MAX, f32::min)
    };
    let user = |op: u32, room: u32, o: [f32; 3], d: [f32; 3]| {
        [op, room, o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), d[0].to_bits(), d[1].to_bits(), d[2].to_bits()]
    };
    // Windows 2 m wide and 1 m high around `middle`, at `turn` of a circle to the grid, and one in a roof.
    let window = |middle: [f32; 3], turn: f32| {
        let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
        let e0 = [-2.0 * s, 2.0 * c, 0.0];
        (Opening { corner: [middle[0] + s, middle[1] - c, middle[2] - 0.5], edges: [e0, [0.0, 0.0, 1.0]], room: 0x1a3, place: 0, tag: 1 },
            [2.0 * c, 2.0 * s, 0.0])
    };
    let mut beyond = |list: &Opening, d: [f32; 3]| {
        rig.set_openings(std::slice::from_ref(list));
        rig.run(&pso, user(0, 0x1a3, [0.0; 3], d), [1, 1, 1], 1);
        let w: Vec<f32> = (0..7).map(|k| f32::from_bits(word(rig.out.1, k))).collect();
        ([w[0], w[1], w[2]], w[3], [w[4], w[5], w[6]])
    };
    let close = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 2e-3);

    let (east, n) = window([3.0, 0.0, 0.0], 0.0);
    let (p, t, cell) = beyond(&east, [1.0, 0.0, 0.0]);
    assert!((t - 3.0).abs() < 1e-4 && close(cell, [2.0, 2.0, 1.5]) && close(p, [5.0, 0.0, 0.0]), "{p:?} {t} {cell:?}");
    assert!(nearest([0.0; 3], 0, east.corner, n) < -2.9, "around the pixel: the house's own probes");
    let up = [0.8, 0.0, 0.6];
    let (slant, _) = window([3.0, 0.0, 2.25], 0.0);
    let (p, ..) = beyond(&slant, up);
    assert!(close(p, [5.0, 0.0, 2.25]), "a steep ray, from where it crosses: {p:?}");
    let (far, _) = window([20.0, 0.0, 0.0], 0.0);
    let (p, _, cell) = beyond(&far, [1.0, 0.0, 0.0]);
    assert!(close(cell, [4.0, 4.0, 3.0]) && close(p, [24.0, 0.0, 0.0]), "past the finest level: {p:?} {cell:?}");
    for k in 0..48 {
        let turn = k as f32 / 48.0;
        let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
        let m = [3.0 * c + 0.11 * k as f32, 3.0 * s, 0.1];
        let (w, n) = window(m, turn);
        let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
        let (p, t, _) = beyond(&w, m.map(|v| v / l));
        assert!((t - l).abs() < 1e-2, "window {k}: {t} of {l}");
        let gap = nearest(p, 0, w.corner, n);
        assert!((0.6..2.7).contains(&gap), "window {k}: its nearest probe {gap} m beyond the plane");
    }
    // A skylight: one cell up.
    let roof = Opening { corner: [-1.0, -1.0, 2.0], edges: [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0]], room: 0x1a3, place: 0, tag: 1 };
    let (p, ..) = beyond(&roof, [0.0, 0.0, 1.0]);
    assert!(close(p, [0.0, 0.0, 3.5]), "{p:?}");

    // The day: noon's outside light, where it turns, 19:00's and midnight's (c3nort47off).
    for (sky, want, off) in [(5000.0, 1.0, 1e-6), (12.5, 0.5, 1e-4), (3.0, 0.003_307, 1e-5), (0.13, 0.0, 1e-6), (0.05, 0.0, 1e-6), (0.0, 0.0, 0.0)] {
        rig.run(&pso, user(1, 0, [sky, 0.0, 0.0], [0.0; 3]), [1, 1, 1], 1);
        let got = f32::from_bits(word(rig.out.1, 0));
        assert!((got - want).abs() <= off, "{sky}: {got}");
    }
    // The second try (the probes at the first point gave nothing): a ray looked up beyond takes its pixel plus one
    // half-cell step (here 0.5, -1, 0.25), the point the title's first try at the pixel weighs from, exactly; any other
    // goes on 1.73 half cells along the way from the first point (5, 0, 2.25), as the title does.
    let (pixel, half) = ([0.25, -1.5, 1.125], [0.5, -1.0, 0.25]);
    for (moved, want) in [(1, [0.75, -2.5, 1.375]), (0, [5.866_025, -1.732_051, 2.683_013])] {
        rig.run(&pso, user(2, moved, pixel, half), [1, 1, 1], 1);
        let got = [0, 1, 2].map(|k| f32::from_bits(word(rig.out.1, k)));
        assert!(if moved == 1 { got == want } else { close(got, want) }, "moved {moved}: {got:?}");
    }
}

/// Round 78 (06bb, LARP_NORT_FLAGS bit 0): openings.hlsli `nort_beyond_opening` (the camera's segment to a surface goes
/// out through an opening of the camera's interior and the surface lies more than NORT_PORTAL_NEAR past its plane) and
/// `nort_ray_out` (a reflected ray from a surface leaves through one: outward, within its edges, more than 0.01 m on).
/// The interior is the room number's bits from 5 up; room 0 takes any opening.
#[test]
fn a_reflected_ray_leaves_through_an_opening_of_the_camera_s_interior() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint room; float ox; float oy; float oz; float ax; float ay; float az; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           float3 o = float3(ox, oy, oz);\n\
           float3 d = float3(ax, ay, az);\n\
           if (op == 0u) {{ out_words.Store(0, nort_ray_out(room, o, d) ? 1u : 2u); }}\n\
           if (op == 1u) {{ out_words.Store(0, nort_beyond_opening(room, o) ? 1u : 2u); }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let run = |rig: &mut Rig, op: u32, room: u32, o: [f32; 3], d: [f32; 3]| {
        let user = [op, room, o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), d[0].to_bits(), d[1].to_bits(), d[2].to_bits()];
        rig.run(&pso, user, [1, 1, 1], 1);
        match word(rig.out.1, 0) {
            1 => true,
            2 => false,
            w => panic!("{w}"),
        }
    };
    let (out, back) = ([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
    assert!(!run(&mut rig, 0, 0x1a3, [0.0; 3], out), "no openings");
    assert!(!run(&mut rig, 1, 0x1a3, [5.0, 0.0, 0.0], [0.0; 3]), "no openings");
    // 2 m by 1 m, 3 m away along x, of room 0x1a3 (interior 13), its outside beyond it.
    rig.set_openings(&[Opening { corner: [3.0, -1.0, -0.5], edges: [[0.0, 2.0, 0.0], [0.0, 0.0, 1.0]], room: 0x1a3, place: 7, tag: 5 }]);
    let mut ask = |op: u32, room: u32, o: [f32; 3], d: [f32; 3]| run(&mut rig, op, room, o, d);
    // The reflected ray from a surface of the room (a floor 1 m before the opening, below its middle).
    let floor = [2.0, 0.0, -0.4];
    for (room, want, what) in [(0x1a3, true, "its room"), (0x1a4, true, "another room of the interior"), (0, true, "any"), (0x1c3, false, "another interior")] {
        assert_eq!(ask(0, room, floor, out), want, "{what}");
    }
    assert!(ask(0, 0x1a3, floor, [2.0, 0.0, 0.0]), "a ray not of unit length");
    let up = [1.0, 0.0, 1.0];
    assert!(!ask(0, 0x1a3, floor, up), "over its top edge (0.5 m) at 1 m on: 0.6 m up");
    let slant = [1.0, 0.0, 0.5];
    assert!(ask(0, 0x1a3, floor, slant), "through it at a slant (0.5 m up at 1 m on: 0.1 m)");
    assert!(!ask(0, 0x1a3, floor, back), "away from it");
    assert!(!ask(0, 0x1a3, [3.2, 0.0, 0.0], out), "from beyond its plane outward");
    assert!(!ask(0, 0x1a3, [5.0, 0.0, 0.0], back), "from beyond its plane inward");
    assert!(!ask(0, 0x1a3, [2.995, 0.0, 0.0], out), "within 0.01 m of its plane");
    // The camera's segment to a surface (camera at 0).
    assert!(ask(1, 0x1a3, [5.0, 0.0, 0.0], [0.0; 3]), "2 m past it");
    assert!(ask(1, 0, [5.0, 0.0, 0.0], [0.0; 3]), "any");
    assert!(!ask(1, 0x1c3, [5.0, 0.0, 0.0], [0.0; 3]), "another interior");
    assert!(!ask(1, 0x1a3, [3.3, 0.0, 0.0], [0.0; 3]), "within NORT_PORTAL_NEAR past it: the room's (a blind, a frame)");
    assert!(!ask(1, 0x1a3, [2.0, 0.0, 0.0], [0.0; 3]), "before it");
    assert!(!ask(1, 0x1a3, [5.0, 3.0, 0.0], [0.0; 3]), "its segment passes beside it (1.8 m to the side at the plane)");
}

/// r91 (06bb, switch bit 3 `skyshare06bb`): openings.hlsli `nort_sky_share`: none of the sky for the picture frame's level
/// rays (7.5 degrees at most), all of it for the doorway floor's (22 and up), rising between, whatever the ray's length.
#[test]
fn a_level_ray_out_of_an_opening_sees_no_sky() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint4 pad; float ax; float ay; float az; uint pad2; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {{ out_words.Store(0, asuint(nort_sky_share(float3(ax, ay, az)))); }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let mut share = |degrees: f32, length: f32| {
        let (s, c) = degrees.to_radians().sin_cos();
        let d = [0.6 * c * length, 0.8 * c * length, s * length];
        rig.run(&pso, [0, 0, 0, 0, d[0].to_bits(), d[1].to_bits(), d[2].to_bits(), 0], [1, 1, 1], 1);
        f32::from_bits(word(rig.out.1, 0))
    };
    for degrees in [-30.0, -0.2, 3.0, 7.5] {
        assert_eq!(share(degrees, 1.0), 0.0, "{degrees}");
    }
    for degrees in [22.0, 28.6, 90.0] {
        assert_eq!(share(degrees, 1.0), 1.0, "{degrees}");
    }
    let mut last = 0.0;
    for k in 0..=24 {
        let s = share(8.0 + 0.5 * k as f32, 1.0);
        assert!(s >= last, "rising: {s} after {last} at {k}");
        last = s;
    }
    assert!((share(14.0, 1.0) - 0.433).abs() < 0.01 && (share(14.0, 5.0) - 0.433).abs() < 0.01, "the length does not matter");
}

/// A day ray stands for its cone (openings.hlsli `nort_opening_cone`, ghost59 D1): of a 64th of the sphere; the share of
/// it an opening covers is 1 well inside, a half on an edge, the same on both sides of it and falling across it, and
/// more than 0 for a ray that passes the opening within its cone's reach, which then has the opening, not the ray
/// alone; a small window's middle does not cover all of a far cone. The way out is one of 16 bins about the opening's
/// axes.
#[test]
fn a_day_ray_s_cone_covers_its_opening_in_part() {
    let openings = std::fs::read_to_string(set().join("openings.hlsli")).expect("the file");
    let cone: f32 = openings.split("#define NORT_CONE_TAN ").nth(1).expect("the cone").split('f').next().expect("it").parse().expect("a figure");
    let half = (31.0f32 / 32.0).acos();
    assert!((cone - half.tan()).abs() < 1e-3, "{cone}: 2 pi (1 - cos a) = 4 pi / 64");
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint room; float cone; float ox; float oy; float oz; float ax; float ay; float az; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           NortOpening r = nort_opening_cone(room, float3(ox, oy, oz), float3(ax, ay, az), cone);\n\
           out_words.Store4(0, uint4(asuint(r.t), r.place, r.tag, asuint(r.c)));\n\
           out_words.Store2(16, uint2(r.inside ? 1u : 2u, r.bin));\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    // (t, place, tag, share, the ray itself through it, its way out) of the ray from o towards a point.
    let look = |rig: &mut Rig, cone: f32, o: [f32; 3], to: [f32; 3]| {
        let v = [to[0] - o[0], to[1] - o[1], to[2] - o[2]];
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let d = v.map(|x| x / l);
        rig.run(&pso, [0x1a3, cone.to_bits(), o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), d[0].to_bits(), d[1].to_bits(), d[2].to_bits()], [1, 1, 1], 1);
        let w = |k: usize| word(rig.out.1, k);
        (f32::from_bits(w(0)), w(1), w(2), f32::from_bits(w(3)), w(4) == 1, w(5))
    };
    // A window 4 m square 3 m off along x (its outside beyond it); a cone of 0.1 m a metre.
    rig.set_openings(&[Opening { corner: [3.0, -2.0, -2.0], edges: [[0.0, 4.0, 0.0], [0.0, 0.0, 4.0]], room: 0x1a3, place: 4, tag: 7 }]);
    let share = |rig: &mut Rig, to: [f32; 3]| look(rig, 0.1, [0.0; 3], to).3;
    let (t, place, tag, c, inside, _) = look(&mut rig, 0.1, [0.0; 3], [3.0, 0.0, 0.0]);
    assert!((t - 3.0).abs() < 1e-4 && (place, tag, c, inside) == (4, 7, 1.0, true), "the middle: {t} {c}");
    for edge in [[3.0, 2.0, 0.0], [3.0, -2.0, 0.0], [3.0, 0.0, 2.0], [3.0, 0.0, -2.0]] {
        let c = share(&mut rig, edge);
        assert!((c - 0.5).abs() < 2e-3, "on the edge at {edge:?}: {c}");
    }
    let (within, beyond) = (share(&mut rig, [3.0, 1.9, 0.0]), share(&mut rig, [3.0, 2.1, 0.0]));
    assert!(within > 0.5 && beyond < 0.5 && (within + beyond - 1.0).abs() < 0.01, "about the edge alike: {within} {beyond}");
    let mut last = 1.0f32;
    for k in 0..=24 {
        let c = share(&mut rig, [3.0, 1.4 + 0.05 * k as f32, 0.0]);
        assert!(c <= last + 1e-6, "falling across the edge: {c} after {last} at {k}");
        assert!(if k == 0 { c == 1.0 } else if k == 24 { c == 0.0 } else { true }, "{k}: {c}");
        last = c;
    }
    // 0.2 m beside it: its cone reaches 0.37 m there.
    let (t, place, tag, c, inside, _) = look(&mut rig, 0.1, [0.0; 3], [3.0, 2.2, 0.0]);
    assert!(t > 3.0 && (place, tag, inside) == (4, 7, false) && c > 0.1 && c < 0.5, "beside it, within the cone: {t} {c}");
    assert_eq!(look(&mut rig, 0.1, [0.0; 3], [3.0, 3.0, 0.0]).3, 0.0, "well beside it");
    assert_eq!(look(&mut rig, 0.0, [0.0; 3], [3.0, 2.2, 0.0]).0, 0.0, "the ray alone: none");
    assert_eq!(look(&mut rig, 0.0, [0.0; 3], [3.0, 1.9, 0.0]).3, 1.0, "the ray alone through it: all");
    // The ways out, from 0.1 m before it: straight out, and steeply along either way of each edge.
    for (to, bin) in [([1.0, 0.0, 0.0], 10), ([0.436, 0.9, 0.0], 15), ([0.436, -0.9, 0.0], 0), ([0.436, 0.0, 0.9], 3), ([0.436, 0.0, -0.9], 12)] {
        let o = [2.9, 0.0, 0.0];
        let got = look(&mut rig, 0.1, o, [o[0] + to[0], to[1], to[2]]);
        assert_eq!((got.3, got.5), (1.0, bin), "along {to:?}");
    }
    // The title's window, 2 m by 1 m, 3 m off, and the probes' own cone: its middle covers 1 of its width and
    // 1 / (2 x 0.768) of its height.
    rig.set_openings(&[Opening { corner: [3.0, -1.0, -0.5], edges: [[0.0, 2.0, 0.0], [0.0, 0.0, 1.0]], room: 0x1a3, place: 4, tag: 7 }]);
    let c = look(&mut rig, cone, [0.0; 3], [3.0, 0.0, 0.0]).3;
    assert!((c - 1.0 / (6.0 * cone)).abs() < 1e-3, "{c}");
}

/// CS_ScreenProbes_TemporalResolve 34fb51b8a0312e82 (`docs/topics/ray-tracing-off.md` "The last frame's light", the
/// resolve): the title blends history and new light per channel in square roots above 1 (the counters' copy of it,
/// `nort_title_blend`), so light that is noisy settles below its mean while a pixel's first frame takes it as it is;
/// in linear light it settles at the mean. The file's nine places of the title's roots and squares all ask
/// `nort_roots` (the title's test and not the change), and the change needs the view at t245 (its size), the camera in
/// a room and the pixel's tile a room's (roommap.hlsli): outdoors the title's blend stays.
#[test]
fn the_resolve_blends_in_linear_light_with_its_flag() {
    let resolve = std::fs::read_to_string(set().join("34fb51b8a0312e82.compute.hlsl")).expect("the file");
    assert_eq!(resolve.matches("&& nort_roots)").count(), 9);
    assert_eq!(
        resolve.matches("bool nort_roots = _2082 && !(nort_linear && nort_room && nort_room_at(float2(_292, _298), _676));").count(),
        1
    );
    assert!(!resolve.contains("&& _2082) ? asuint(sqrt") && !resolve.contains("&& _2082) ? asuint(_25"), "a place left the title's");
    // refl77: the pixel's room by its own depth where the room's is kept (roommap.hlsli room_by_depth), else its tile;
    // the map is asked nowhere else (a mixed tile flipped the blend of a whole tile).
    assert!(resolve.contains("bool room = room_by_depth(uv, z, kept);\n    return kept ? room : roommap_get(uv);"));
    assert_eq!(resolve.matches("roommap_get(").count(), 1, "only in nort_room_at");
    assert_eq!(resolve.matches("nort_room_at(float2(_292, _298), _676)").count(), 3);
    assert!(resolve.contains("nort_flag.GetDimensions(nort_w, nort_h);") && resolve.contains("nort_linear = nort_w != 0u;"));
    assert_eq!(resolve.matches("nort_room = camera_in_room(nort_known);").count(), 1);
    let text = std::fs::read_to_string(set().join("34fb51b8a0312e82.compute.inputs")).expect("the file");
    // C3HUNT: this test pins the release flavor. resolve_pin_checks_masks_and_bands
    // checks the extra counters of the dev flavor.
    let release = text.lines().filter(|l| !l.starts_with("dev ")).collect::<Vec<_>>().join("\n");
    let d = inputs(&release).expect("it reads");
    assert!(d.as_translation);
    // The counters' bytes as the code adds them (the blocks test checks only each file's first block).
    let c = d.counts.as_ref().expect("counts");
    assert_eq!((c.bytes(), c.more.iter().map(|m| m.bytes()).collect::<Vec<_>>()), (0x478..0x480, vec![0x638..0x640]));
    assert!(resolve.contains("InterlockedAdd64(0x478u,") && resolve.contains("InterlockedAdd64(0x638u,"));
    let flag: Vec<_> = d.inputs.iter().map(|i| (i.k, &i.sources[..], i.table, i.byte, i.pair)).collect();
    assert_eq!(flag, [(5, &super::tests::SCREEN_TRACES[..], 5, 0xa0, false)]);
    let (from, to) = ("float nort_title_blend(", "float nort_sane(");
    let own = &resolve[resolve.find(from).expect("the blend")..resolve.find(to).expect("after it")];
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint on; float n; float h; float w; uint x0; uint x1; uint x2; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {own}\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           if (op == 0u) {{ out_words.Store(0, asuint(nort_title_blend(n, h, w, on != 0u))); }}\n\
           if (op == 1u) {{\n\
             float hist = 0.0f;\n\
             [loop] for (uint k = 1u; k <= 64u; k++) {{\n\
               float x = ((k & 1u) != 0u) ? 1.0f : 49.0f;\n\
               hist = nort_title_blend(x, hist, 1.0f - 1.0f / float(min(k, 16u)), on != 0u);\n\
               if (k == 2u) {{ out_words.Store(4, asuint(hist)); }}\n\
             }}\n\
             out_words.Store(0, asuint(hist));\n\
           }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, false).0);
    let user = |op: u32, on: bool, n: f32, h: f32, w: f32| [op, u32::from(on), n.to_bits(), h.to_bits(), w.to_bits(), 0, 0, 0];
    let got = |rig: &mut Rig, u: [u32; 8], k: usize| {
        rig.run(&pso, u, [1, 1, 1], 1);
        f32::from_bits(word(rig.out.1, k))
    };
    // One blend half and half: roots (1 + 4) / 2 squared, linear (1 + 16) / 2; below 1 both are linear.
    for (on, n, h, want) in [(true, 1.0, 16.0, 6.25), (false, 1.0, 16.0, 8.5), (true, 0.25, 0.81, 0.53)] {
        let v = got(&mut rig, user(0, on, n, h, 0.5), 0);
        assert!((v - want).abs() < 1e-5, "{on} {n} {h}: {v}");
    }
    // Light of 1 and 49 in turn (mean 25) over 64 frames, N up to 16: the second frame is 16 against 25, and the
    // roots settle near 16 (the 64th frame 16.75), the linear blend near 25 (25.74): 0.65 of it.
    for (on, second, last) in [(true, 16.0, 16.747_774), (false, 25.0, 25.739_24)] {
        let v = got(&mut rig, user(1, on, 0.0, 0.0, 0.0), 0);
        let s = f32::from_bits(word(rig.out.1, 1));
        assert!((s - second).abs() < 1e-3 && (v - last).abs() < 1e-2, "{on}: frame 2 {s}, frame 64 {v}");
    }
}

/// The resolve's young pixels (ghost57, ghost58; `docs/topics/ray-tracing-off.md` "The last frame's light"): with the
/// flag, the camera in a room and a room's tile, a pixel of 14 frames of history or fewer, below its class's most,
/// growing or reset (not held young by its trust), takes as its new light (prior * mean + new) / (prior + 1): mean the
/// history of the places 16-128 pixels beside it whose last depth lies within a tenth of its own and whose history is 1
/// frame or more, each weighted by its frames; prior the day's share times (most / N - 1), N its frames and most its
/// class's (15 at most), so that by full day its own new light counts 1 / most in what is stored, as a settled pixel's
/// (none below a share of 0.01: evening and night as before) (`nort_seed`); else as it came. A place of another class
/// than the pixel's (the title's, bits 6-7 of the frames' word) does not count; where none 16-128 pixels off does, those
/// 256 then 512 off (ghost59), and those only where the last frame hid the pixel's place behind something nearer (its
/// history's place on that screen, its last depth there under 0.9 of its own: him); a pixel the camera turned into view
/// or whose history the title refused as the camera moved takes its new light as it came (turn71: the fast turn's
/// patches), and `far` says how bright the refused places were. Only a camera's far jump (bit 1 of b48d's hold word,
/// openings.rs FAR) stops it. The young and seeded pixels are counted at 0xde0 with the share their light lay off the
/// mean; settle73's pixels asked of and answered by this frame's places (`nort_now`) at 0x478 and 0x638.
#[test]
fn a_young_pixel_s_new_light_is_seeded_by_its_neighbours_by_day() {
    let resolve = std::fs::read_to_string(set().join("34fb51b8a0312e82.compute.hlsl")).expect("the file");
    assert_eq!(
        resolve
            .matches("nort_new = nort_seed(nort_new, float2(_797, _799), _676, float2(_105, _106), _2001, nort_frames, nort_flag, _1990, nort_day, nort_n, _2460, _741, nort_band, nort_off, nort_had, nort_far);")
            .count(),
        1
    );
    assert_eq!(resolve.matches("uint nort_n = _2454;").count(), 1);
    assert_eq!(resolve.matches("bool nort_grows = !_2294 || (int(_1945) <= int(_2451));").count(), 1);
    assert_eq!(
        resolve
            .matches("if (nort_linear && nort_room && nort_grows && (int(nort_n) < int(_2460)) && (nort_n <= NORT_SEED_YOUNG) && nort_room_at(float2(_292, _298), _676))")
            .count(),
        1
    );
    // No seed on a camera's far jump (bit 1 of roomcells.hlsli RC_HOLD_AT, openings.rs FAR): its places are another
    // place's. A quick turn about him and a jump of the outside's light (bit 0 alone) hold the cells and not the seed
    // (c3nort58play2: young pixels unseeded by day as many as the cells held; c3nort59play: 0.87-0.97 seeded with cuts).
    assert_eq!(resolve.matches("nort_day = ((nort_sky.z & 2u) != 0u) ? 0.0f : nort_day_share(nort_outside);").count(), 1);
    assert!(!resolve.contains("nort_cap("), "ghost53's cap is replaced by the seed");
    assert!(!resolve.contains("nort_prior") && !resolve.contains("NORT_SEED_PRIOR"), "ghost57's fixed prior is gone");
    assert!(!resolve.contains("sqrt(_630)") && !resolve.contains("sqrt(_625)") && !resolve.contains("sqrt(_700)"), "a place took the title's new light");
    assert!(!resolve.contains(": _631)") && !resolve.contains(": _626)") && !resolve.contains(": _701)"), "a place took the title's new light");
    assert!(!resolve.contains("nort_count_blend("), "ghost58 counts the strips, not the blend both ways");
    assert!(!resolve.contains("nort_contrast(") && !resolve.contains("nort_pair"), "turn71's far seeds replace ghost58's strip pairs");
    // settle73: the pixels nort_now was asked for and those it answered replace turn71's far seeds and their share.
    assert!(!resolve.contains("nort_far_refused") && !resolve.contains("nort_far_share"), "turn71's far counters are replaced");
    assert_eq!(resolve.matches("nort_now_taken = (nort_places >= NORT_NOW_LEAST) ? 1.0f : 0.0f;").count(), 2);
    // trail79: the young pixels bit 6 kept from the seed (trail_unseeded, 0xdd8) in the same sum.
    assert_eq!(resolve.matches("float3 s = WaveActiveSum(float3(nort_unsettled, nort_now_taken, nort_trail_unseeded));").count(), 1);
    assert!(resolve.contains("gi_counts.InterlockedAdd64(0xdd8u, uint64_t(s.z), o);"));
    assert_eq!(resolve.matches("if (nort_flag(NORT_FLAG_TRAIL34FB))").count(), 1);
    assert!(resolve.contains("gi_counts.InterlockedAdd64(0x478u, uint64_t(s.x), o);") && resolve.contains("gi_counts.InterlockedAdd64(0x638u, uint64_t(s.y), o);"));
    assert!(resolve.contains("gi_counts.InterlockedAdd64(0xde8u,") && resolve.contains("gi_counts.InterlockedAdd64(0xdf0u,"));
    let (from, to) = ("#define NORT_SEED_YOUNG", "// The end of nort_seed");
    let own = &resolve[resolve.find(from).expect("the seed")..resolve.find(to).expect("after it")];
    let (hist, frames, depth) = (INPUTS_AT, INPUTS_AT + 1, INPUTS_AT + 2);
    let source = format!(
        "cbuffer C : register(b0, space0) {{ float n; float z; float u; float v; float day; float sky; uint young; uint most; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         Texture2D<float4> heap_Texture2D_float4(uint i) {{ Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }}\n\
         {own}\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           float off;\n\
           bool seeded;\n\
           float far;\n\
           float3 got = nort_seed(float3(n, n, n), float2(u, v), z, float2(640.0f, 8.0f), {hist}u, {frames}u, heap_Texture2D_float4({depth}u), 1.0f, day, young, most & 0xffffu, most >> 16u, 0.0f, off, seeded, far);\n\
           out_words.Store4(0, uint4(asuint(got.x), asuint(got.z), asuint(off), seeded ? 1u : 0u));\n\
           out_words.Store2(16, uint2(asuint(nort_day_share(sky)), asuint(far)));\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, false).0);
    // A row of 640 by 8; the pixel in its middle (320, 4): the places beside it at 16-128 to the left and right, the ring
    // of 256 (64 and 576) where those give none, those above and below and at 512 off the texture. Frames as the
    // history's word keeps them: bits 0-3 of the texel's bits (a normal float, 1 + its frames' ulps), the title's class
    // in bits 6-7. Each side's (light, frames, class) within 200 pixels of the pixel (`near`) and beyond (`far`). `place`:
    // the pixel's history's place (its column, 320.5 in the middle, off the row past 640) and the last depth of column 320
    // (4: the pixel's own surface; 2: something nearer hid it, as he does).
    let count = |f: u32, class: u32| f32::from_bits(0x3f80_0000 | f | (class << 6));
    let v = 4.5f32 / 8.0;
    let mid = (320.5f32, 4.0f32);
    type Side = (f32, u32, u32);
    let ask = |rig: &mut Rig, near: [Side; 2], far: [Side; 2], d: f32, n: f32, day: f32, young: u32, most: u32, class: u32, sky: f32, place: (f32, f32)| {
        let at = move |x: u32| {
            let side = usize::from(x >= 320);
            if x.abs_diff(320) < 200 { near[side] } else { far[side] }
        };
        let u = place.0 / 640.0;
        rig.texture_in(hist, [640, 8], false, |x, _| [at(x).0; 4]);
        rig.texture_in(frames, [640, 8], false, |x, _| [count(at(x).1, at(x).2); 4]);
        rig.texture_in(depth, [640, 8], false, |x, _| [if x == 320 && place.1 < 4.0 { place.1 } else { d }; 4]);
        rig.run(&pso, [n.to_bits(), 4.0f32.to_bits(), u.to_bits(), v.to_bits(), day.to_bits(), sky.to_bits(), young, most | (class << 16)], [1, 1, 1], 1);
        (
            f32::from_bits(word(rig.out.1, 0)),
            f32::from_bits(word(rig.out.1, 1)),
            f32::from_bits(word(rig.out.1, 2)),
            word(rig.out.1, 3),
            f32::from_bits(word(rig.out.1, 4)),
            f32::from_bits(word(rig.out.1, 5)),
        )
    };
    // (day, history left and right, frames left and right, last depth, new light, the pixel's frames, its class's most)
    // -> the light kept, the share off the neighbours' mean (|n - m| / (n + m)), seeded or not. By full day what is
    // stored, (1 - 1/N) h + kept / N, takes the new light at 1 / most.
    let third = 2.0f32 / 3.0;
    let first = 19.0f32 / 15.0;
    for (day, light, f, d, n, young, most, want, off_want, seeded_want) in [
        (1.0, [1.0, 1.0], [8, 8], 4.0, 5.0, 1, 15, first, third, 1),        // just uncovered: (14 * 1 + 5) / 15
        (1.0, [1.0, 1.0], [8, 8], 4.0, 5.0, 3, 15, 1.8, third, 1),          // its third frame: (4 * 1 + 5) / 5
        (1.0, [1.0, 1.0], [8, 8], 4.0, 5.0, 14, 15, 71.0 / 15.0, third, 1), // its 14th: (1/14 + 5) / (15/14)
        (1.0, [1.0, 1.0], [8, 8], 4.0, 5.0, 1, 6, 5.0 / 3.0, third, 1),     // a class of 6: (5 + 5) / 6
        (1.0, [1.0, 1.0], [8, 8], 4.0, 5.0, 1, 16, first, third, 1),        // a most above 15 counts as 15
        (1.0, [1.0, 1.0], [0, 0], 4.0, 5.0, 1, 15, 5.0, 0.0, 0),            // none with history: as it came
        (1.0, [1.0, 1.0], [1, 1], 4.0, 5.0, 1, 15, first, third, 1),        // places seeded a frame ago count (ghost59)
        (1.0, [1.0, 1.0], [2, 2], 4.0, 5.0, 1, 15, first, third, 1),        // places just seeded themselves count
        (1.0, [1.0, 1.0], [8, 8], 4.5, 5.0, 1, 15, 5.0, 0.0, 0),            // another surface (12.5 % deeper)
        (1.0, [1.0, 1.0], [8, 8], -4.2, 5.0, 1, 15, first, third, 1),       // the depth's sign is a mark: 5 % off
        (1.0, [1.0, 1.0], [8, 8], 4.0, 0.2, 1, 15, 14.2 / 15.0, third, 1),  // a dark copy is lifted as a bright one is lowered
        (1.0, [1.0, 1.0], [8, 8], 4.0, 1.0, 1, 15, 1.0, 0.0, 1),            // as its neighbours: unchanged
        (1.0, [1.0, 3.0], [8, 8], 4.0, 5.0, 1, 15, 2.2, 3.0 / 7.0, 1),      // the mean of both sides (2): (28 + 5) / 15
        (1.0, [1.0, 3.0], [8, 4], 4.0, 5.0, 1, 15, 17.0 / 9.0, 0.5, 1),     // weighted by frames (5/3): (70/3 + 5) / 15
        (1.0, [1.0, 3.0], [8, 0], 4.0, 5.0, 1, 15, first, third, 1),        // of those with history only
        (0.5, [1.0, 1.0], [8, 8], 4.0, 5.0, 1, 15, 1.5, third, 1),          // half the day: (7 + 5) / 8
        (0.02, [1.0, 1.0], [8, 8], 4.0, 5.0, 1, 15, 5.28 / 1.28, third, 1), // the evening's end, still seeded: prior 0.28
        (0.009, [1.0, 1.0], [8, 8], 4.0, 5.0, 1, 15, 5.0, 0.0, 0),          // under 0.01 (ghost57's 0.03 / 3): as it came
        (0.0, [1.0, 1.0], [8, 8], 4.0, 5.0, 1, 15, 5.0, 0.0, 0),            // night: as it came
    ] {
        let near = [(light[0], f[0], 0), (light[1], f[1], 0)];
        let (r, b, off, seeded, _, far) = ask(&mut rig, near, near, d, n, day, young, most, 0, 0.0, mid);
        assert!((r - want).abs() < 1e-5 && (b - want).abs() < 1e-5, "{day} {light:?} {f:?} {d} {n} {young} {most}: {r} {b}");
        assert!((off - off_want).abs() < 1e-5 && seeded == seeded_want, "{day} {light:?} {f:?} {d} {n}: off {off}, seeded {seeded}");
        assert!((far + 1.0).abs() < 1e-6, "{day} {light:?} {f:?} {d} {n}: far {far}");
    }
    // The title's class (bits 6-7 of the frames' word, as its own history test reads them; c3nort57play's captures: 1
    // Jason, 0 the walls, 3 the furniture) and the far rings (ghost59), those only where the last frame hid the pixel's
    // place behind something nearer (turn71: `hid`, its last depth 2 against 4): (near, far, the pixel's class, its
    // history's place) -> kept, off, seeded, and the share of luma refused far places had (-1: none refused).
    let wall = (1.0f32, 8u32, 0u32);
    let his = (1.0f32, 8u32, 1u32);
    let none = (1.0f32, 0u32, 0u32);
    let far_wall = (3.0f32, 8u32, 0u32);
    let far_his = (3.0f32, 8u32, 1u32);
    let hid = (320.5f32, 2.0f32);
    for (near, far, class, place, want, off_want, seeded_want, far_want) in [
        ([his, his], [his, his], 0, mid, 5.0, 0.0, 0, -1.0),                       // a wall beside him: none of its class
        ([his, his], [his, his], 1, mid, first, third, 1, -1.0),                   // he beside himself
        ([wall, (3.0, 8, 1)], [wall, (3.0, 8, 1)], 0, mid, first, third, 1, -1.0), // his history on one side is left out
        ([none, none], [far_wall, far_wall], 0, hid, 47.0 / 15.0, 0.25, 1, -1.0),  // far inside his last outline: the ring of 256
        ([wall, wall], [far_wall, far_wall], 0, hid, first, third, 1, -1.0),       // the ring of 256 only where the nearer give none
        ([none, none], [far_his, far_his], 0, hid, 5.0, 0.0, 0, -1.0),             // nor of another class there
        ([none, none], [far_wall, none], 0, hid, 47.0 / 15.0, 0.25, 1, -1.0),      // one side of it
        // turn71: nothing hid it (the title refused its history as the camera moved): another surface 256 off is no seed.
        ([none, none], [far_wall, far_wall], 0, mid, 5.0, 0.0, 0, 3.0 / 8.0),
        // The camera turned it into view: its history's place lies past the last screen's edge. 260 pixels past it only
        // the ring of 512 reaches the screen (column 388): refused; 60 past, the ring of 64 does (as on the screen).
        ([wall, wall], [wall, wall], 0, (900.5, 4.0), 5.0, 0.0, 0, 1.0 / 6.0),
        ([far_wall, far_wall], [far_wall, far_wall], 0, (900.5, 4.0), 5.0, 0.0, 0, 3.0 / 8.0),
        ([wall, wall], [wall, wall], 0, (700.5, 4.0), first, third, 1, -1.0),
        ([wall, wall], [wall, wall], 0, (650.5, 4.0), first, third, 1, -1.0), // 10 past: the ring of 16
    ] {
        let (r, b, off, seeded, _, refused) = ask(&mut rig, near, far, 4.0, 5.0, 1.0, 1, 15, class, 0.0, place);
        assert!((r - want).abs() < 1e-5 && (b - want).abs() < 1e-5, "{near:?} {far:?} {class} {place:?}: {r} {b}");
        assert!((off - off_want).abs() < 1e-5 && seeded == seeded_want, "{near:?} {far:?} {class} {place:?}: off {off}, seeded {seeded}");
        assert!((refused - far_want).abs() < 1e-5, "{near:?} {far:?} {class} {place:?}: far {refused}, want {far_want}");
    }
    // The day's share as roomcells.hlsli's rc_day_share: x = 0.04 * sky / 0.5, x^4 / (1 + x^4).
    for (sky, want) in [(0.0f32, 0.0f32), (1.0, 4.096e-5 / (1.0 + 4.096e-5)), (12.5, 0.5), (125.0, 1.0e4 / (1.0 + 1.0e4))] {
        let side = (1.0f32, 8u32, 0u32);
        let (_, _, _, _, share, _) = ask(&mut rig, [side; 2], [side; 2], 4.0, 5.0, 1.0, 1, 15, 0, sky, mid);
        assert!((share - want).abs() < 1e-5 * want.max(1.0), "sky {sky}: share {share}, want {want}");
    }
}

/// settle73 (`docs/topics/ray-tracing-off.md` "The last frame's light"): after a fast turn the strip it shows has no
/// history (its place off the last screen) and the title stores its new light as it came, one frame of the probes, which
/// by day lies 0.15-0.23 off its neighbours' mean (c3nort72play's resolve_seed_off); a young pixel adds its own at 1/N.
/// `nort_now` gives such a pixel this frame's mean of its own and the places 16-128 pixels off in eight ways on its
/// surface (this frame's depth within a tenth, the normal within about 25 degrees, the material bits 0x47 alike), with 4
/// places at least, else its own; `nort_seed`'s band holds the neighbours' history mean within 1.25 of that mean's luma.
/// A frame of 320 x 320, the pixel in its middle of new light 5 among places of 1 (depth 1 m: device 1, zc 1, zk 2).
#[test]
fn a_pixel_without_history_takes_this_frame_s_mean_of_its_surface() {
    let resolve = std::fs::read_to_string(set().join("34fb51b8a0312e82.compute.hlsl")).expect("the file");
    for pin in [
        "bool nort_none = (asuint(_769.x) == 0u) || !((abs(mad(_799, -2.0f, 1.0f)) < 1.0f) && (abs(mad(_797, 2.0f, -1.0f)) < 1.0f));",
        "if (nort_none && nort_linear && nort_room && nort_room_at(float2(_292, _298), _676))",
        "float3 nort_first = nort_now(float3(_630, _625, _700), uint2(_55, _57), float2(_105, _106), _676, _425, _501, _590, nort_views.x, nort_views.y, nort_views.z, nort_views.w, nort_places);",
        "nort_new = nort_now(nort_new, uint2(_55, _57), float2(_105, _106), _676, _425, _501, _590, nort_views.x, nort_views.y, nort_views.z, nort_views.w, nort_places);",
        "float nort_band = (nort_places >= NORT_NOW_LEAST) ? NORT_NOW_BAND : 0.0f;",
        "return uint4(nort_view(t5 + 480u), nort_view(t4 + 2752u), nort_view(t5 + 64u), nort_view(t4 + 1856u));",
        "_2539 = nort_first_b;",
        "_4357 = nort_first_b;",
    ] {
        assert_eq!(resolve.matches(pin).count(), 1, "{pin}");
    }
    for gone in ["_2539 = _701;", "_2541 = _631;", "_4357 = _701;", "_4359 = _631;"] {
        assert!(!resolve.contains(gone), "a pixel of no history stores its own new light as it came: {gone}");
    }
    let (from, to) = ("#define NORT_SEED_YOUNG", "// The end of nort_seed");
    let own = &resolve[resolve.find(from).expect("the seed")..resolve.find(to).expect("after it")];
    let (light, depth, normals, classes) = (INPUTS_AT, INPUTS_AT + 1, INPUTS_AT + 2, INPUTS_AT + 3);
    let (hist, frames, zlast) = (INPUTS_AT, INPUTS_AT + 1, INPUTS_AT + 2);
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; float n; uint px; uint py; float z; float band; float u; float v; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         Texture2D<float4> heap_Texture2D_float4(uint i) {{ Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }}\n\
         {own}\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           if (op == 0u) {{\n\
             uint places;\n\
             float3 got = nort_now(float3(n, n, n), uint2(px, py), float2(320.0f, 320.0f), z, 1.0f, 1.0f, 2.0f, {light}u, {depth}u, {normals}u, {classes}u, places);\n\
             out_words.Store2(0, uint2(asuint(got.y), places));\n\
           }} else {{\n\
             float off;\n\
             bool seeded;\n\
             float far;\n\
             float3 got = nort_seed(float3(n, n, n), float2(u, v), z, float2(640.0f, 8.0f), {hist}u, {frames}u, heap_Texture2D_float4({zlast}u), 1.0f, 1.0f, 1u, 15u, 0u, band, off, seeded, far);\n\
             out_words.Store2(0, uint2(asuint(got.y), seeded ? 1u : 0u));\n\
           }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, false).0);
    // A normal as the title's three bytes (two 12-bit octahedral coordinates), byte k as (k + 0.5) / 255 so that 255
    // times it truncates to k: a wall facing the camera (0, 0, 1) and a floor (0, 1, 0). The material bits in a normal
    // float's low bits (as the seed test's frames).
    let octa = |x: u32, y: u32| {
        let bits = x | (y << 12);
        [0u32, 8, 16].map(|s| (((bits >> s) & 255) as f32 + 0.5) / 255.0)
    };
    let (wall, floor) = (octa(2048, 2048), octa(2048, 4095));
    // Each case's frame: (light, device depth, normal, material bits) of a texel; the right half (x > 160) or a few
    // places on the pixel's row differ.
    let at = move |case: u32, x: u32, y: u32| -> (f32, f32, [f32; 3], u32) {
        let right = x > 160;
        match case {
            1 if right => (1.0, 1.5, wall, 0),     // another depth: 2 m against 1
            2 if right => (1.0, 1.0, floor, 0),    // the floor
            3 if right => (1.0, 1.0, wall, 0x40),  // another history class
            4 if right => (1.0, 1.0, wall, 0x08),  // bits outside the mask
            5 => (1.0, 0.0, wall, 0),              // the sky all round
            6 if !(y == 160 && (96..160).contains(&x)) => (1.0, 0.0, wall, 0), // three places (16, 32, 64 left)
            7 if !(y == 160 && (32..160).contains(&x)) => (1.0, 0.0, wall, 0), // four (and 128)
            _ => (1.0, 1.0, wall, 0),
        }
    };
    // (case, the pixel) -> (its light, places): every place (5 + 32) / 33; the left half's five ways (5 + 20) / 21.
    for (case, px, want, places_want) in [
        (0u32, (160u32, 160u32), 37.0f32 / 33.0, 32u32),
        (1, (160, 160), 25.0 / 21.0, 20),
        (2, (160, 160), 25.0 / 21.0, 20),
        (3, (160, 160), 25.0 / 21.0, 20),
        (4, (160, 160), 37.0 / 33.0, 32),
        (5, (160, 160), 5.0, 0),
        (6, (160, 160), 5.0, 3),
        (7, (160, 160), 9.0 / 5.0, 4),
        (0, (8, 160), 25.0 / 21.0, 20), // by the frame's edge: the places off it are none
    ] {
        rig.texture_in(light, [320, 320], false, |x, y| [at(case, x, y).0; 4]);
        rig.texture_in(depth, [320, 320], false, |x, y| [at(case, x, y).1; 4]);
        rig.texture_in(normals, [320, 320], false, |x, y| {
            let n = at(case, x, y).2;
            [n[0], n[1], n[2], 0.0]
        });
        rig.texture_in(classes, [320, 320], false, |x, y| [f32::from_bits(0x3f80_0000 | at(case, x, y).3); 4]);
        rig.run(&pso, [0, 5.0f32.to_bits(), px.0, px.1, 1.0f32.to_bits(), 0, 0, 0], [1, 1, 1], 1);
        let (got, places) = (f32::from_bits(word(rig.out.1, 0)), word(rig.out.1, 1));
        assert!((got - want).abs() < 1e-5 && places == places_want, "case {case} {px:?}: {got} of {places}, want {want} of {places_want}");
    }
    // The seed by full day, N 1, most 15 (the seed test's row of 640 x 8, history 1 of 8 frames all round, depth 4): band
    // 0 as before, (14 + n) / 15; band 1.25 holds the mean's luma within n / 1.25 and n x 1.25.
    rig.texture_in(hist, [640, 8], false, |_, _| [1.0; 4]);
    rig.texture_in(frames, [640, 8], false, |_, _| [f32::from_bits(0x3f80_0000 | 8); 4]);
    rig.texture_in(zlast, [640, 8], false, |_, _| [4.0; 4]);
    for (band, n, want) in [
        (0.0f32, 5.0f32, 19.0f32 / 15.0),
        (1.25, 5.0, (14.0 * 4.0 + 5.0) / 15.0),
        (1.25, 1.1, (14.0 + 1.1) / 15.0),
        (1.25, 0.5, (14.0 * 0.625 + 0.5) / 15.0),
        (1.25, 0.0, 0.0),
    ] {
        let user = [1, n.to_bits(), 0, 0, 4.0f32.to_bits(), band.to_bits(), (320.5f32 / 640.0).to_bits(), (4.5f32 / 8.0).to_bits()];
        rig.run(&pso, user, [1, 1, 1], 1);
        let (got, seeded) = (f32::from_bits(word(rig.out.1, 0)), word(rig.out.1, 1));
        assert!((got - want).abs() < 1e-5 && seeded == 1, "band {band}, n {n}: {got} (seeded {seeded}), want {want}");
    }
}

/// gi.hlsli's `gi_same`, `gi_old`, the march and `gi_guide`, roomcells.hlsli's `rc_own`
/// (`docs/topics/ray-tracing-off.md` "The last frame's light"): a wall 4 m away before which the last
/// frame showed someone at 2 m, in columns 9 to 12 of 16, the picture moving by 4 pixels. What he
/// covered takes none of his light for a room's pixel, whole texels of the half-size picture at a
/// time; what he did not cover takes its own, also where the depth's sign is set; with the last
/// frame's depth and the pair's other texture switched off all is as it was before.
#[test]
fn the_last_frame_s_light_is_taken_of_the_same_surface_only() {
    const MOTION: u32 = INPUTS_AT + INPUTS_OF.len() as u32;
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint room; float ox; float oy; float oz; float ax; float ay; float az; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         #include \"roomcells.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           GiCtx c = (GiCtx)0;\n\
           c.valid = true;\n\
           c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
           c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
           c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
           c.c8 = 1.0f;\n\
           uint side = op == 3u ? 128u : 16u;\n\
           c.dims = float2(side, side);\n\
           c.dtex = uint2(side, side);\n\
           c.rtex = uint2(8u, 8u);\n\
           c.mv = {MOTION}u;\n\
           c.has_mv = true;\n\
           c.decode = 1.0f;\n\
           float3 o = float3(ox, oy, oz);\n\
           uint test = 0u;\n\
           float2 young;\n\
           if (op == 0u || op == 3u) {{\n\
             float l = gi_guide(c, o, room != 0u, test, young).x;\n\
             out_words.Store4(0, uint4(asuint(l), test, asuint(young)));\n\
           }}\n\
           if (op == 1u) {{ float l = rc_own(c, float2(ox, oy), test).x; out_words.Store2(0, uint2(asuint(l), test)); }}\n\
           if (op == 2u) {{\n\
             GiHit h = gi_march(c, o, float3(0.0f, 0.0f, 1.0f), 0.1f, 250.0f, 0.0f);\n\
             uint was = (h.hit ? 1u : 0u) | (h.refused_old ? 2u : 0u);\n\
             uint off = gi_old(h, room != 0u) ? 1u : 0u;\n\
             out_words.Store4(0, uint4(asuint(h.light.x), was, off, h.hit ? 1u : 0u));\n\
           }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let him = |x: u32| (9..13).contains(&x);
    rig.texture_in(DEPTH, [16, 16], false, |_, _| [0.25, 0.0, 0.0, 0.0]);
    rig.texture_in(MOTION, [16, 16], false, |_, _| [4.0, 0.0, 0.0, 0.0]);
    // The lit picture at half the size: 10 where he was, the wall 1. The bounce light: of the frame before 3, the last 2.
    rig.texture_in(INPUTS_AT, [8, 8], false, |x, _| if him(2 * x) || him(2 * x + 1) { [10.0; 4] } else { [1.0; 4] });
    rig.texture_in(INPUTS_AT + 1, [16, 16], false, |_, _| [3.0; 4]);
    let depth = |x: u32, y: u32| if him(x) { 2.0 } else if y % 2 == 0 { 4.02 } else { -3.98 };
    // At view depth 4 (the guide's own point) and 3 (the ray's start: it meets the wall at its 6th step, 4.36 m).
    let at = |px: f32, z: f32| (2.0 * (px + 0.5) / 16.0 - 1.0) * z;
    let ask = |rig: &mut Rig, op: u32, room: u32, o: [f32; 3]| {
        rig.run(&pso, [op, room, o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), 0, 0, 0], [1, 1, 1], 1);
        (f32::from_bits(word(rig.out.1, 0)), word(rig.out.1, 1), word(rig.out.1, 2), word(rig.out.1, 3))
    };
    rig.texture_none(INPUTS_AT + 4);
    for on in [true, false] {
        if on {
            rig.texture_in(INPUTS_AT + 2, [16, 16], false, |x, y| [depth(x, y); 4]);
            rig.texture_in(INPUTS_AT + 3, [16, 16], false, |x, _| if him(x) { [10.0; 4] } else { [2.0; 4] });
        } else {
            rig.texture_none(INPUTS_AT + 2);
            rig.texture_none(INPUTS_AT + 3);
        }
        for px in 0..12u32 {
            let was = px + 4;
            let half_his = him(was & !1) || him(was | 1);
            let (x, y) = (px as f32, 8.0);
            for room in [0, 1] {
                // Its own bounce light, pixel by pixel.
                let (l, test, ..) = ask(&mut rig, 0, room, [at(x, 4.0), -at(y, 4.0), 4.0]);
                let want = match (on, him(was), room) {
                    (false, ..) => (3.0, 0),
                    (true, false, _) => (2.0, 1),
                    (true, true, 0) => (10.0, 2),
                    _ => (0.0, 2),
                };
                assert_eq!((l, test), want, "the bounce light, on {on}, pixel {px}, room {room}");
                // The march's, and what a pixel of a room makes of it (nearer the edge the ray starts off the screen).
                if px < 3 {
                    continue;
                }
                let (l, met, off, hit) = ask(&mut rig, 2, room, [at(x, 4.358), -at(y, 4.358), 3.0]);
                let light = if half_his { 10.0 } else { 1.0 };
                let want = match (on && half_his, room) {
                    (false, _) => (light, 1, 0, 1),
                    (true, 0) => (10.0, 2, 0, 1),
                    _ => (0.0, 2, 1, 0),
                };
                assert_eq!((l, met, off, hit), want, "the march, on {on}, pixel {px}, room {room}");
            }
            // The cells' own light.
            let (l, test, ..) = ask(&mut rig, 1, 0, [(x + 0.5) / 16.0, (y + 0.5) / 16.0, 0.0]);
            let want = match (on, half_his) {
                (false, _) => (if half_his { 10.0 } else { 1.0 }, 0),
                (true, false) => (1.0, 1),
                _ => (-1.0, 2),
            };
            assert_eq!((l, test), want, "the cells', on {on}, pixel {px}");
        }
    }
    // A wider picture, he in columns 40 to 69, a step of the floor 3 m nearer left of column 8: a room's pixel he covered
    // takes the bounce light of the nearest place beside him on its own plane, never the step's or his.
    rig.texture_in(DEPTH, [128, 128], false, |_, _| [0.25, 0.0, 0.0, 0.0]);
    rig.texture_in(MOTION, [128, 128], false, |_, _| [0.0; 4]);
    let z = |x: u32| match x {
        0..=7 => 1.0,
        40..=69 => 2.0,
        _ => 4.0,
    };
    rig.texture_in(INPUTS_AT + 2, [128, 128], false, |x, _| [z(x); 4]);
    rig.texture_in(INPUTS_AT + 3, [128, 128], false, |x, _| if z(x) == 4.0 { [1.0 + x as f32; 4] } else { [1000.0; 4] });
    let at = |px: u32| (2.0 * (px as f32 + 0.5) / 128.0 - 1.0) * 4.0;
    for (px, room, want) in [
        (30, 1, (31.0, 1)),    // not covered: its own
        (60, 1, (77.0, 3)),    // 16 to the right
        (45, 1, (30.0, 3)),    // 16 to the left: 61 is his
        (54, 1, (71.0, 3)),    // 70, the first that is not his
        (45, 0, (1000.0, 2)),  // no room's: as it was
        (4, 1, (21.0, 3)),     // the step's, uncovered: 20 is the floor
    ] {
        let (l, test, own, beside) = ask(&mut rig, 3, room, [at(px), -at(64), 4.0]);
        assert_eq!((l, test, own, beside), (want.0, want.1, 0, 0), "a place beside, pixel {px}, room {room}");
    }
}

/// refl72 (`docs/topics/ray-tracing-off.md` "Indoors", Reflections; water): gi.hlsli's `gi_over_depth` and `gi_open_of`.
/// A depth plane 4 m away over 16 x 16, a column 2 m away at x = 9: a reflecting surface lies over the depth buffer's at
/// 3 and 1 m, not within 0.25 m of it (3.9), on it or behind it, beside the near column (the nearest of the 3 x 3
/// decides), off the screen or without a camera; over the sky (depth 0) at 50 m it does. Such a surface's miss is open
/// (the title's miss light) unless the camera and its tile are in a room; else a room's tile is closed, elsewhere by light.
/// glass77: a pane (`gi_over_own_depth`) is judged by its own pixel alone: beside the column it lies over (it did not:
/// Jason's edge and the door's frame turned a pane's samples beside them to the outside's light, c3nort76play).
/// Round 78 (bit 1, `gi_pane_own_depth`): a pane also has no pixel of the 3 x 3 holding its own depth; the column's own
/// sample whose pixel took the plane behind is refused (a silhouette), not a pane.
#[test]
fn a_surface_over_the_depth_takes_the_title_s_miss() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint flag; float ox; float oy; float oz; uint tile; uint cam; float by_light; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         [numthreads(1, 1, 1)] void main() {{\n\
           GiCtx c = (GiCtx)0;\n\
           c.valid = flag != 0u;\n\
           c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
           c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
           c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
           c.c8 = 1.0f;\n\
           c.dims = float2(16.0f, 16.0f);\n\
           c.dtex = uint2(16u, 16u);\n\
           if (op == 0u) {{ out_words.Store(0, gi_over_depth(c, float3(ox, oy, oz)) ? 1u : 2u); }}\n\
           if (op == 1u) {{ out_words.Store(0, asuint(gi_open_of(tile != 0u, cam != 0u, flag != 0u, by_light))); }}\n\
           if (op == 2u) {{ out_words.Store(0, gi_over_own_depth(c, float3(ox, oy, oz)) ? 1u : 2u); }}\n\
           if (op == 3u) {{ bool e = true; bool p = gi_pane_own_depth(c, float3(ox, oy, oz), e); out_words.Store(0, (p ? 1u : 2u) | (e ? 4u : 0u)); }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let run = |rig: &mut Rig, op: u32, flag: bool, o: [f32; 3], tile: bool, cam: bool, by_light: f32| {
        let user = [op, u32::from(flag), o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), u32::from(tile), u32::from(cam), by_light.to_bits()];
        rig.run(&pso, user, [1, 1, 1], 1);
        word(rig.out.1, 0)
    };
    // The place of pixel (x, 8)'s centre at view depth z.
    let at = |x: f32, z: f32| [(2.0 * (x + 0.5) / 16.0 - 1.0) * z, -(2.0 * 8.5 / 16.0 - 1.0) * z, z];
    let over = |rig: &mut Rig, valid: bool, o: [f32; 3]| match run(rig, 0, valid, o, false, false, 0.0) {
        1 => true,
        2 => false,
        w => panic!("{w}"),
    };
    // Device depth 1 / z (c8 1, c12 -1): 4 m, the column 2 m.
    rig.texture_in(DEPTH, [16, 16], false, |x, _| [if x == 9 { 0.5 } else { 0.25 }, 0.0, 0.0, 0.0]);
    for (z, want) in [(3.0, true), (1.0, true), (3.9, false), (4.0, false), (4.5, false)] {
        assert_eq!(over(&mut rig, true, at(4.0, z)), want, "at {z} m");
    }
    assert!(!over(&mut rig, true, at(8.0, 3.0)), "beside the near column: its 2 m decides");
    assert!(over(&mut rig, true, at(6.0, 3.0)), "two pixels off it");
    assert!(!over(&mut rig, true, [40.0, 0.0, 3.0]), "off the screen");
    assert!(!over(&mut rig, false, at(4.0, 3.0)), "no camera");
    // glass77: a pane (06bb's gi_front) by its own pixel alone: beside the near column (Jason's edge, the door's frame)
    // it lies over the 4 m behind it as the pane's other samples do; on the column, within 0.25 m, behind, off the
    // screen or without a camera it does not.
    let own = |rig: &mut Rig, valid: bool, o: [f32; 3]| match run(rig, 2, valid, o, false, false, 0.0) {
        1 => true,
        2 => false,
        w => panic!("{w}"),
    };
    assert!(own(&mut rig, true, at(8.0, 3.0)), "beside the near column: its own 4 m");
    assert!(own(&mut rig, true, at(10.0, 3.0)), "on the column's other side");
    assert!(own(&mut rig, true, at(4.0, 1.0)));
    for (x, z) in [(9.0, 3.0), (9.0, 1.9), (4.0, 3.9), (4.0, 4.5)] {
        assert!(!own(&mut rig, true, at(x, z)), "at pixel {x}, {z} m");
    }
    assert!(own(&mut rig, true, at(9.0, 1.5)), "in front of the column by 0.5 m");
    assert!(!own(&mut rig, true, [40.0, 0.0, 3.0]), "off the screen");
    assert!(!own(&mut rig, false, at(4.0, 3.0)), "no camera");
    // Round 78, bit 1 (gi_pane_own_depth): a pane is over by its own pixel and no pixel of the 3 x 3 holds its depth;
    // (pane, edge) where the own pixel lies behind but a pixel of the 3 x 3 holds the sample's depth (a silhouette).
    let pane = |rig: &mut Rig, valid: bool, o: [f32; 3]| match run(rig, 3, valid, o, false, false, 0.0) {
        1 => (true, false),
        2 => (false, false),
        6 => (false, true),
        w => panic!("{w}"),
    };
    assert_eq!(pane(&mut rig, true, at(4.0, 3.0)), (true, false), "a pane over the 4 m plane");
    assert_eq!(pane(&mut rig, true, at(8.0, 3.0)), (true, false), "a pane beside the near column (Jason's arm)");
    assert_eq!(pane(&mut rig, true, at(8.0, 2.0)), (false, true), "the column's own sample whose pixel took the 4 m: refused");
    assert_eq!(pane(&mut rig, true, at(8.0, 2.04)), (false, true), "within 0.05 m of the column's depth");
    assert_eq!(pane(&mut rig, true, at(8.0, 1.9)), (true, false), "0.1 m in front of the column: a pane");
    for (x, z) in [(9.0, 3.0), (4.0, 3.9), (4.0, 4.5)] {
        assert_eq!(pane(&mut rig, true, at(x, z)), (false, false), "at pixel {x}, {z} m");
    }
    assert_eq!(pane(&mut rig, true, [40.0, 0.0, 3.0]), (false, false), "off the screen");
    assert_eq!(pane(&mut rig, false, at(4.0, 3.0)), (false, false), "no camera");
    rig.texture_in(DEPTH, [16, 16], false, |_, _| [0.0; 4]);
    assert!(over(&mut rig, true, at(4.0, 50.0)), "over the sky");
    let open = |rig: &mut Rig, over: bool, tile: bool, cam: bool, by_light: f32| {
        f32::from_bits(run(rig, 1, over, [0.0; 3], tile, cam, by_light))
    };
    assert_eq!(open(&mut rig, true, true, false, 0.0), 1.0, "over the depth, a room's tile, the camera outside: water, a pane");
    assert_eq!(open(&mut rig, true, true, true, 0.0), 0.0, "the camera in the room: a pane seen from inside stays closed");
    assert_eq!(open(&mut rig, true, false, true, 0.0), 1.0, "over the depth, no room's tile");
    assert_eq!(open(&mut rig, true, false, false, 0.4), 1.0);
    assert_eq!(open(&mut rig, false, true, false, 0.4), 0.0, "a room's surface (floor71)");
    for by_light in [0.0, 0.4, 1.0] {
        assert_eq!(open(&mut rig, false, false, false, by_light), by_light, "elsewhere by light");
    }
}

/// room73 (`docs/topics/ray-tracing-off.md` "Indoors", seen from outside): the facade. b48d's room pixel, the camera
/// outside, puts the view depth where the camera's ray to it came in through an opening of its room into its tile's
/// word of this frame's bank (roomcells.hlsli `rc_facade_put`), the farthest of the tile's; none where the ray meets
/// no opening of the room, the room has none, or it is not asked. The readers take the greater of the two banks
/// (roommap.hlsli `room_facade_get`); the day bins' take empties the last frame's bank's word with the bin's sums
/// (`rc_day_take`). What lies beyond it by 0.5 m and a tenth of its depth (a see-through cell) or 0.4 m and 2 % (06bb's
/// pane: `rc_beyond_facade`) is judged as from inside; nothing without a facade. 06bb's ray that met a face its
/// surface lies behind (`rc_behind_of`, the house's front from outside) met none. The programs use them so.
#[test]
fn a_room_s_glass_seen_from_outside_is_judged_from_inside() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint room; float ox; float oy; float oz; uint n; float u; float v; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         #include \"roomcells.hlsli\"\n\
         [numthreads(32, 1, 1)] void main() {{\n\
           uint lane = WaveGetLaneIndex();\n\
           RcFrame f = (RcFrame)0;\n\
           f.valid = true;\n\
           f.n = n;\n\
           f.sky = 1.0f;\n\
           GiCtx c = (GiCtx)0;\n\
           c.valid = true;\n\
           c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
           c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
           c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
           c.c8 = 1.0f;\n\
           c.dims = float2(16.0f, 16.0f);\n\
           c.dtex = uint2(16u, 16u);\n\
           float3 o = float3(ox, oy, oz);\n\
           if ((op == 0u) && (lane == 0u)) {{ rc_facade_put(f, true, room, o, o.z, float2(u, v)); }}\n\
           if ((op == 1u) && (lane == 0u)) {{ out_words.Store(0, asuint(room_facade_get(float2(u, v)))); }}\n\
           if ((op == 2u) && (lane == 0u)) {{ out_words.Store(0, rc_beyond_facade(c, o) ? 1u : 2u); }}\n\
           if ((op == 3u) && (lane == 0u)) {{ out_words.Store(0, room_beyond_facade(float2(u, v), oz, ROOM_FACADE_CELL, ROOM_FACADE_CELL_SHARE) ? 1u : 2u); }}\n\
           if ((op == 4u) && (lane == 0u)) {{ out_words.Store(0, rc_behind_of(c, o, float3(0.0f, 0.0f, u), v) ? 1u : 2u); }}\n\
           if (op == 5u) {{ rc_day_take(f, room, lane, 1.0f); }}\n\
           if ((op == 6u) && (lane == 0u)) {{ out_words.Store(0, gi_counts.Load(room)); }}\n\
           if ((op == 7u) && (lane == 0u)) {{ rc_facade_put(f, false, room, o, o.z, float2(u, v)); }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let run = |rig: &mut Rig, op: u32, room: u32, o: [f32; 3], n: u32, uv: [f32; 2]| {
        let user = [op, room, o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), n, uv[0].to_bits(), uv[1].to_bits()];
        rig.run(&pso, user, [1, 1, 1], 1);
        word(rig.out.1, 0)
    };
    let facade = |rig: &mut Rig, uv: [f32; 2]| f32::from_bits(run(rig, 1, 0, [0.0; 3], 0, uv));
    let yes = |w: u32| match w {
        1 => true,
        2 => false,
        w => panic!("{w}"),
    };
    // Windows 2 x 2 m across the view, facing the camera (out of their rooms towards it): room 0x1a3's at 3 m, 0x1a4's
    // at 4.5 m.
    let window = |z: f32, room: u32, place: u32| Opening { corner: [-1.0, -1.0, z], edges: [[0.0, 2.0, 0.0], [2.0, 0.0, 0.0]], room, place, tag: place + 1 };
    rig.set_openings(&[window(3.0, 0x1a3, 0), window(4.5, 0x1a4, 1)]);
    let middle = [0.5, 0.5];
    assert_eq!(facade(&mut rig, middle), 0.0, "none yet");
    // The middle's tile (16, 8): bin 272, its bank 0's word at RC_DAY_AT + 80 x 272 + 44.
    let word_at = 0x411c0 + 80 * 272 + 44;
    run(&mut rig, 0, 0x1a3, [0.0, 0.0, 5.0], 0, middle);
    assert!((facade(&mut rig, middle) - 3.0).abs() < 1e-4, "{}", facade(&mut rig, middle));
    let (bank0, bank1) = (f32::from_bits(run(&mut rig, 6, word_at, [0.0; 3], 0, middle)), run(&mut rig, 6, word_at + 32, [0.0; 3], 0, middle));
    assert!((bank0 - 3.0).abs() < 1e-4 && bank1 == 0, "{bank0} {bank1}");
    run(&mut rig, 0, 0x1a3, [0.0, 0.0, 4.0], 0, middle);
    assert!((facade(&mut rig, middle) - 3.0).abs() < 1e-4, "a nearer pixel through the same window");
    run(&mut rig, 0, 0x1a4, [0.0, 0.0, 6.0], 1, middle);
    assert!((facade(&mut rig, middle) - 4.5).abs() < 1e-4, "the other bank's farther one");
    // No opening of its room crossed, no opening, not asked.
    let side = [0.75, 0.5];
    run(&mut rig, 0, 0x1a3, [2.5, 0.0, 5.0], 1, side);
    run(&mut rig, 0, 0x1a5, [2.5, 0.0, 5.0], 1, side);
    run(&mut rig, 7, 0x1a3, [0.0, 0.0, 5.0], 1, side);
    assert_eq!(facade(&mut rig, side), 0.0);
    // Beyond it: cells by 0.5 m and a tenth (4.5 + 0.52 at 5.2 m), 06bb's panes by 0.4 m and 2 % (4.9 m).
    let cell = |rig: &mut Rig, uv: [f32; 2], z: f32| yes(run(rig, 3, 0, [0.0, 0.0, z], 0, uv));
    assert!(!cell(&mut rig, middle, 5.0) && cell(&mut rig, middle, 5.2) && !cell(&mut rig, side, 50.0));
    let pane = |rig: &mut Rig, o: [f32; 3]| yes(run(rig, 2, 0, o, 0, middle));
    assert!(!pane(&mut rig, [0.0, 0.0, 4.85]) && pane(&mut rig, [0.0, 0.0, 4.95]), "a window's pane stays, a table beyond does not");
    assert!(!pane(&mut rig, [0.0, 0.0, -1.0]) && !pane(&mut rig, [2.0, 0.0, 5.0]), "behind the camera; no facade there");
    // The take of place 17 (bin 272 is its first): frame 2 empties bank 1, frame 1 bank 0.
    run(&mut rig, 5, 17, [0.0; 3], 2, middle);
    assert!((facade(&mut rig, middle) - 3.0).abs() < 1e-4, "bank 1 emptied, bank 0 stays");
    run(&mut rig, 5, 17, [0.0; 3], 1, middle);
    assert_eq!(facade(&mut rig, middle), 0.0, "both emptied");
    assert!(!pane(&mut rig, [0.0, 0.0, 50.0]), "no facade: nothing judged");

    // 06bb: a plane 4 m off facing the camera (device depth 1 / z): a ray from behind it (6 m) back to it met its back.
    rig.texture_in(DEPTH, [16, 16], false, |_, _| [0.25, 0.0, 0.0, 0.0]);
    let behind = |rig: &mut Rig, oz: f32, dz: f32| yes(run(rig, 4, 0, [0.0, 0.0, oz], 0, [dz, 2.0]));
    assert!(behind(&mut rig, 6.0, -1.0) && !behind(&mut rig, 2.0, 1.0));

    // The programs: b48d puts the facade with the camera outside and looks a day ray up beyond its opening only with the
    // camera in a room (from outside the bin's light kept from inside); 06bb judges its panes and refuses hits behind;
    // aab1 and 36f0 judge their cells.
    let code = |hash: &str| std::fs::read_to_string(set().join(format!("{hash}.compute.hlsl"))).expect("the file");
    let (b48d, o6bb) = (code("b48d48f8304e5bd3"), code("06bb6e728c7c99bf"));
    for pin in [
        "rc_facade_put(rc, gi_room && !rc_inside && ((_198 & 15u) == 2u), _875, float3(_460, _464, _448),",
        "if (nort_out && rc.valid && rc_inside && (rc_day_share(rc.sky) > max(gi_jitter(_198, _199), 0.01f)))",
    ] {
        assert_eq!(b48d.matches(pin).count(), 1, "b48d: {pin}");
    }
    let cells = std::fs::read_to_string(set().join("roomcells.hlsli")).expect("the file");
    assert!(cells.contains("r.kept = (r.own || (!ours && (keeps || (day && !inside && can)))) && rc_day_kept("));
    for pin in [
        "bool gi_glass_in = !gi_cam && (gi_front || gi_over) && gi_px_room && rc_beyond_facade(gi_ctx, float3(_792, _797, _800));",
        "bool gi_tile = gi_px_room && (gi_cam || !gi_front || gi_glass_in);",
        "if (gi_tile && !gi_cam && gi_hit.hit && rc_behind_of(gi_ctx, float3(_792, _797, _800), float3(_787, _790, _785), gi_hit.t))",
        "float gi_open = gi_open_of(gi_tile, gi_cam || gi_glass_in, gi_over, gi_open_by_light);",
    ] {
        assert_eq!(o6bb.matches(pin).count(), 1, "06bb: {pin}");
    }
    assert_eq!(code("aab1b3c7248ee5de").matches("room_beyond_facade(float2(_211, _217), _441, ROOM_FACADE_CELL, ROOM_FACADE_CELL_SHARE)").count(), 1);
    // refl77: with the camera in a room, aab1's and 36f0's cells by the depth behind them where the room's is kept.
    assert_eq!(code("aab1b3c7248ee5de").matches("bool nort_room_tile = (nort_camera && nort_kept) ? nort_by_depth : roommap_get(float2(_211, _217));").count(), 1);
    let gather = code("36f04a4ed0ad1d9b");
    assert_eq!(gather.matches("bool gi_by_depth = room_by_depth(float2(_462, _457), gi_zb, gi_kept);").count(), 1);
    assert_eq!(gather.matches("bool gi_tile = (gi_cam && gi_kept) ? gi_by_depth : roommap_get(float2(_462, _457));").count(), 1);
}

/// water76 (`docs/topics/ray-tracing-off.md` "Indoors", Reflections): the room's depth. With the camera in a room b48d
/// puts into the facade's words, negated, the farthest view depth of a room's pixel of the tile, -0 for a pixel of no room
/// (roommap.hlsli `room_inner_put`); the readers take the greater of the two banks (`room_inner_get`: -1 where the last
/// frame's camera was outside), the facade's readers see none (`room_facade_get` 0), and the day bins' take empties the
/// last frame's bank. 06bb's surface over the depth buffer beyond it by 0.5 m and a tenth (gi.hlsli `gi_beyond_room`) is
/// the outside's: water through the door at 30 m keeps the title's miss whatever its room map tile; a glass table before
/// the floor, one within 1 m of the camera, and any where nothing is known stay as the tile says. Fails before water76
/// (no such functions; 06bb closed such water in on a room's tile).
#[test]
fn water_seen_from_a_room_keeps_the_title_s_miss() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint room; float ox; float oy; float oz; uint n; float u; float v; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         #include \"roomcells.hlsli\"\n\
         [numthreads(32, 1, 1)] void main() {{\n\
           uint lane = WaveGetLaneIndex();\n\
           RcFrame f = (RcFrame)0;\n\
           f.valid = true;\n\
           f.n = n;\n\
           f.sky = 1.0f;\n\
           GiCtx c = (GiCtx)0;\n\
           c.valid = true;\n\
           c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
           c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
           c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
           c.c8 = 1.0f;\n\
           c.dims = float2(16.0f, 16.0f);\n\
           c.dtex = uint2(16u, 16u);\n\
           float3 o = float3(ox, oy, oz);\n\
           if ((op == 0u) && (lane == 0u)) {{ room_inner_put(n, true, room != 0u, oz, float2(u, v)); }}\n\
           if ((op == 1u) && (lane == 0u)) {{ out_words.Store(0, asuint(room_inner_get(float2(u, v)))); }}\n\
           if ((op == 2u) && (lane == 0u)) {{ out_words.Store(0, gi_beyond_room(c, o) ? 1u : 2u); }}\n\
           if ((op == 3u) && (lane == 0u)) {{ out_words.Store(0, asuint(room_facade_get(float2(u, v)))); }}\n\
           if (op == 4u) {{ rc_day_take(f, room, lane, 1.0f); }}\n\
           if ((op == 5u) && (lane == 0u)) {{ rc_facade_put(f, true, room, o, o.z, float2(u, v)); }}\n\
           if ((op == 6u) && (lane == 0u)) {{ room_inner_put(n, false, true, oz, float2(u, v)); }}\n\
           if ((op == 7u) && (lane == 0u)) {{ out_words.Store(0, gi_faces_up(o, float3(u, v, asfloat(room))) ? 1u : 2u); }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let run = |rig: &mut Rig, op: u32, room: u32, o: [f32; 3], n: u32, uv: [f32; 2]| {
        let user = [op, room, o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), n, uv[0].to_bits(), uv[1].to_bits()];
        rig.run(&pso, user, [1, 1, 1], 1);
        word(rig.out.1, 0)
    };
    let middle = [0.5, 0.5];
    let inner = |rig: &mut Rig| f32::from_bits(run(rig, 1, 0, [0.0; 3], 0, middle));
    let facade = |rig: &mut Rig| f32::from_bits(run(rig, 3, 0, [0.0; 3], 0, middle));
    let put = |rig: &mut Rig, room: u32, z: f32, n: u32| {
        run(rig, 0, room, [0.0, 0.0, z], n, middle);
    };
    // The surface 06bb asks about lies at the middle (the camera's axis) at view depth z.
    let beyond = |rig: &mut Rig, o: [f32; 3]| match run(rig, 2, 0, o, 0, middle) {
        1 => true,
        2 => false,
        w => panic!("{w}"),
    };
    let at = |z: f32| [0.0, 0.0, z];
    // A window of room 0x1a3 2 x 2 m across the view at 3 m (room73's), for the facade with the camera outside.
    rig.set_openings(&[Opening { corner: [-1.0, -1.0, 3.0], edges: [[0.0, 2.0, 0.0], [2.0, 0.0, 0.0]], room: 0x1a3, place: 0, tag: 1 }]);
    assert_eq!(inner(&mut rig), -1.0, "none yet");
    assert!(!beyond(&mut rig, at(30.0)), "nothing known: the tile says");
    run(&mut rig, 5, 0x1a3, [0.0, 0.0, 5.0], 0, middle);
    assert!((facade(&mut rig) - 3.0).abs() < 1e-4, "the facade, the camera outside");
    assert_eq!(inner(&mut rig), -1.0, "the camera was outside: no room's depth");
    assert!(!beyond(&mut rig, at(30.0)));
    // The camera in the room: a pixel of no room (the bay's bed through the door) leaves -0, above the facade's word.
    put(&mut rig, 0, 30.0, 0);
    assert_eq!(facade(&mut rig), 0.0, "the facade's readers see none");
    assert_eq!(inner(&mut rig), 0.0, "the tile's pixels none a room's");
    assert!(beyond(&mut rig, at(30.0)) && beyond(&mut rig, at(1.2)), "water through the door: the outside's");
    assert!(!beyond(&mut rig, at(0.8)), "within 1 m of the camera: the room's");
    // Room pixels: the farthest of the tile's, the greater of the banks; not asked, nothing.
    put(&mut rig, 1, 4.0, 0);
    put(&mut rig, 1, 3.0, 0);
    put(&mut rig, 0, 30.0, 0);
    assert_eq!(inner(&mut rig), 4.0);
    put(&mut rig, 1, 5.0, 1);
    run(&mut rig, 6, 0, [0.0, 0.0, 50.0], 1, middle);
    assert_eq!(inner(&mut rig), 5.0, "the other bank's farther one");
    assert_eq!(facade(&mut rig), 0.0);
    // Beyond 5 m by 0.5 m and a tenth: 5.55 m.
    assert!(!beyond(&mut rig, at(3.0)), "a glass table before the floor");
    assert!(!beyond(&mut rig, at(5.5)) && beyond(&mut rig, at(5.6)) && beyond(&mut rig, at(30.0)));
    assert!(!beyond(&mut rig, [40.0, 0.0, 30.0]), "off the screen");
    // The take of place 17 (the middle's bin 272): frame 2 empties bank 1, frame 1 bank 0.
    run(&mut rig, 4, 17, [0.0; 3], 2, middle);
    assert_eq!(inner(&mut rig), 4.0, "bank 1 emptied, bank 0 stays");
    run(&mut rig, 4, 17, [0.0; 3], 1, middle);
    assert_eq!(inner(&mut rig), -1.0, "both emptied");
    assert!(!beyond(&mut rig, at(30.0)));
    // water76-check (gi.hlsli `gi_faces_up`): only a surface facing up (world z) is taken out, by the half vector of the
    // camera's way to it and its mirrored ray: the bay 30 m out and 3 m down, a glass table, not a door's pane seen from
    // inside (its middle tiles hold no room pixel), a pane facing down, nor a ray along the camera's way.
    let mirror = |o: [f32; 3], n: [f32; 3]| {
        let l = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt();
        let v = [o[0] / l, o[1] / l, o[2] / l];
        let k = 2.0 * (v[0] * n[0] + v[1] * n[1] + v[2] * n[2]);
        [v[0] - k * n[0], v[1] - k * n[1], v[2] - k * n[2]]
    };
    let up = |rig: &mut Rig, o: [f32; 3], d: [f32; 3]| match run(rig, 7, d[2].to_bits(), o, 0, [d[0], d[1]]) {
        1 => true,
        2 => false,
        w => panic!("{w}"),
    };
    let (bay, table, pane) = ([30.0, 0.0, -3.0], [3.0, 0.0, -1.0], [3.0, 1.0, -0.5]);
    assert!(up(&mut rig, bay, mirror(bay, [0.0, 0.0, 1.0])), "the bay");
    assert!(up(&mut rig, bay, mirror(bay, [0.0, 0.5, 0.866])), "a wave 30 degrees off");
    assert!(up(&mut rig, table, mirror(table, [0.0, 0.0, 1.0])), "a glass table (the room's depth decides)");
    assert!(!up(&mut rig, pane, mirror(pane, [-1.0, 0.0, 0.0])), "a door's pane seen from inside");
    assert!(!up(&mut rig, pane, mirror(pane, [-0.94, 0.0, 0.342])), "a pane 70 degrees off up");
    assert!(!up(&mut rig, [3.0, 0.0, 2.0], mirror([3.0, 0.0, 2.0], [0.0, 0.0, -1.0])), "a skylight's pane from below");
    assert!(!up(&mut rig, [5.0, 0.0, 0.0], [1.0, 0.0, 0.0]) && !up(&mut rig, [0.0; 3], [0.0, 0.0, 1.0]), "no half vector");

    // The programs: b48d puts the room's depth with the camera in a room; 06bb takes such water out of the room before its
    // panes and tile are judged.
    let code = |hash: &str| std::fs::read_to_string(set().join(format!("{hash}.compute.hlsl"))).expect("the file");
    let (b48d, o6bb) = (code("b48d48f8304e5bd3"), code("06bb6e728c7c99bf"));
    assert_eq!(b48d.matches("room_inner_put(rc.n, rc.valid && rc_inside && ((_198 & 63u) == 2u), gi_room,").count(), 1);
    let out = "bool gi_over_out = gi_over && gi_cam && gi_px_room && gi_faces_up(float3(_792, _797, _800), float3(_787, _790, _785)) && gi_beyond_room(gi_ctx, float3(_792, _797, _800));";
    let taken = "gi_px_room = gi_px_room && !gi_over_out;";
    let tile = "bool gi_tile = gi_px_room && (gi_cam || !gi_front || gi_glass_in);";
    for pin in [out, taken, tile] {
        assert_eq!(o6bb.matches(pin).count(), 1, "06bb: {pin}");
    }
    let (a, b, c) = (o6bb.find(out).unwrap(), o6bb.find(taken).unwrap(), o6bb.find(tile).unwrap());
    assert!(a < b && b < c, "06bb: the water is taken out before the tile is judged");
}

/// refl72 (`docs/topics/ray-tracing-off.md` "Indoors", Reflections): gi.hlsli's `gi_in_room_px` (06bb, `GI_INSTANCES`): a
/// pixel's room by its instance this frame and the room map where that instance shows and showed. 128 x 64 pixels, a
/// tile each; a floor 4 m away (instance 0x102) from column 20 on, a deck (0x203) left of it; the map's tiles a room's
/// over the floor but where he stood the frame before (columns 60 to 69: his, the outside's), and one tile of the deck a
/// room's (10, 32). This frame he stands two columns on (62 to 71, no instance). The floor he uncovered (60, 61) is a
/// room's though its tile is not; the deck's tile that says room is overruled; a place of no instance, a surface over the
/// depth buffer and one within 1 m of a camera in a room keep the tile. Without the last frame's depth the uncovered
/// places' own tiles weigh in (here the vote goes outside); without the picture, the tile.
#[test]
fn a_pixel_s_room_is_its_instance_s() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint over; float ox; float oy; float oz; uint4 none; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         #define GI_INSTANCES\n\
         {BEFORE_GI}\
         [numthreads(1, 1, 1)] void main() {{\n\
           GiCtx c = (GiCtx)0;\n\
           c.valid = true;\n\
           c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
           c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
           c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
           c.c8 = 1.0f;\n\
           c.dims = float2(128.0f, 64.0f);\n\
           c.dtex = uint2(128u, 64u);\n\
           bool known;\n\
           bool cam = camera_in_room(known);\n\
           bool tile;\n\
           bool by;\n\
           bool room = gi_in_room_px(c, float3(ox, oy, oz), over != 0u, cam, tile, by);\n\
           out_words.Store3(0, uint3(room ? 1u : 0u, tile ? 1u : 0u, by ? 1u : 0u));\n\
         }}\n"
    );
    const INSTANCES: u32 = INPUTS_AT + 1; // t243
    const LAST: u32 = INPUTS_AT + 2; // t245
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let (floor, deck) = (0x0102u32, 0x0203u32);
    let him_now = |x: u32| (62..72).contains(&x);
    let him_before = |x: u32| (60..70).contains(&x);
    let instance = move |x: u32, _: u32| {
        let i = if him_now(x) { 0xffff } else if x < 20 { deck } else { floor };
        [0.0, 0.0, (i & 255) as f32 / 255.0, (i >> 8) as f32 / 255.0]
    };
    rig.texture_in(DEPTH, [128, 64], false, |_, _| [0.25, 0.0, 0.0, 0.0]);
    rig.texture_in(INSTANCES, [128, 64], false, instance);
    rig.texture_in(LAST, [128, 64], false, |x, _| [if him_before(x) { 2.0 } else { 4.0 }; 4]);
    let mut map = [0u32; 256];
    for y in 0..64u32 {
        for x in 0..128u32 {
            if (x >= 20 && !him_before(x)) || (x, y) == (10, 32) {
                let t = y * 128 + x;
                map[(t >> 5) as usize] |= 1 << (t & 31);
            }
        }
    }
    rig.set_counts(MAP, &map);
    rig.set_counts(CAMERA, &[0x8000_1fff]);
    // (a room's, the map's tile, the instance's places decided) of pixel (x, 32)'s surface at view depth z.
    let ask = |rig: &mut Rig, x: u32, z: f32, over: bool| {
        let o = [(2.0 * (x as f32 + 0.5) / 128.0 - 1.0) * z, -(2.0 * 32.5 / 64.0 - 1.0) * z, z];
        rig.run(&pso, [u32::from(over), o[0].to_bits(), o[1].to_bits(), o[2].to_bits(), 0, 0, 0, 0], [1, 1, 1], 1);
        (word(rig.out.1, 0), word(rig.out.1, 1), word(rig.out.1, 2))
    };
    assert_eq!(ask(&mut rig, 60, 4.0, false), (1, 0, 1), "the floor he uncovered: a room's, his tile the outside's");
    assert_eq!(ask(&mut rig, 61, 4.0, false), (1, 0, 1));
    assert_eq!(ask(&mut rig, 40, 4.0, false), (1, 1, 1), "the floor");
    assert_eq!(ask(&mut rig, 10, 4.0, false), (0, 1, 1), "the deck, its tile a room's: the deck's places say outside");
    assert_eq!(ask(&mut rig, 66, 4.0, false), (0, 0, 0), "him: no instance, the tile");
    assert_eq!(ask(&mut rig, 60, 4.0, true), (0, 0, 0), "over the depth buffer: the picture is of what lies behind");
    rig.set_counts(CAMERA, &[0xc000_0005]);
    assert_eq!(ask(&mut rig, 60, 0.5, false), (1, 1, 0), "within 1 m of a camera in a room");
    rig.set_counts(CAMERA, &[0x8000_1fff]);
    rig.texture_none(LAST);
    assert_eq!(ask(&mut rig, 60, 4.0, false), (0, 0, 1), "without the last frame's depth his tiles weigh in");
    rig.texture_none(INSTANCES);
    assert_eq!(ask(&mut rig, 40, 4.0, false), (1, 1, 0), "without the picture: the tile");
    assert_eq!(ask(&mut rig, 60, 4.0, false), (0, 0, 0));
    // refl77 (roommap.hlsli `room_by_depth`): the camera in a room and the room's depth kept for the facade tile (32 x 16
    // over the picture; row 8 here, column (x + 0.5) / 4), the surface's own depth decides before tile and instance:
    // within the farthest room pixel (5 m) by 0.5 m and a tenth the room's, beyond it the outside's. A mixed tile's floor
    // (his old tile, the map's outside) is the room's; the bay through the door on a room's tile the outside's, and past a
    // room 1 m deep; a tile of no room's pixel (-0: him or the bay filled it) tells nothing, the instance and tile decide
    // (refl77-check; here the tile: no picture). Not over the depth buffer, nor with the camera outside. Fails before
    // refl77 (the tile: 0 and 1).
    let facade = |tx: u32| 0x411ec + 80 * (8 * 32 + tx);
    rig.set_counts(facade(16), &[(-5.0f32).to_bits()]);
    rig.set_counts(facade(10), &[(-5.0f32).to_bits()]);
    rig.set_counts(facade(25), &[0x8000_0000]);
    rig.set_counts(facade(30), &[(-1.0f32).to_bits()]);
    rig.set_counts(CAMERA, &[0xc000_0005]);
    assert_eq!(ask(&mut rig, 66, 4.0, false), (1, 0, 1), "the floor on a tile the map gave the outside");
    assert_eq!(ask(&mut rig, 40, 5.4, false), (1, 1, 1));
    assert_eq!(ask(&mut rig, 40, 30.0, false), (0, 1, 1), "the bay through the door on a room's tile");
    assert_eq!(ask(&mut rig, 120, 4.0, false), (0, 1, 1), "beyond a room 1 m deep");
    assert_eq!(ask(&mut rig, 100, 4.0, false), (1, 1, 0), "a tile of no room's pixel: the tile");
    assert_eq!(ask(&mut rig, 66, 4.0, true), (0, 0, 0), "over the depth buffer: the tile");
    rig.set_counts(CAMERA, &[0x8000_1fff]);
    assert_eq!(ask(&mut rig, 66, 4.0, false), (0, 0, 0), "the camera outside: the tile");
}

/// refl72 (water's blocks; `docs/topics/ray-tracing-off.md` "Indoors", Reflections): gi.hlsli's march with `GI_REFINE`
/// (06bb). A ray from (0, -40, 40) along +z over 64 x 64 pixels: rows 0 to 43 show a surface (an island) `wall` metres
/// away, those below the far sea at 1000 m; the ray's place on the screen enters the island's rows 106.7 m out. Its 13th
/// step (122.9 m, the one before 97.3 m) lies 22.9 m behind the island at 100 m, within the step's extent: taken whole, a
/// hit (the smear upward). Halved three times, the first place behind is 106.9 m, 6.9 m behind against 3.7 m of the last
/// halving's extent and the bias: the ray passed behind it, no hit. A wall at 120 m it goes into stays a hit.
#[test]
fn a_far_hit_is_refined_by_halving() {
    let source = |refine: &str| {
        format!(
            "cbuffer C : register(b0, space0) {{ uint4 none; uint4 more; }};\n\
             RWByteAddressBuffer out_words : register(u0, space0);\n\
             {refine}\
             {BEFORE_GI}\
             [numthreads(1, 1, 1)] void main() {{\n\
               GiCtx c = (GiCtx)0;\n\
               c.valid = true;\n\
               c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
               c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
               c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
               c.c8 = 1.0f;\n\
               c.dims = float2(64.0f, 64.0f);\n\
               c.dtex = uint2(64u, 64u);\n\
               c.rtex = uint2(32u, 32u);\n\
               c.decode = 1.0f;\n\
               GiHit h = gi_march(c, float3(0.0f, -40.0f, 40.0f), float3(0.0f, 0.0f, 1.0f), 1.0f, 250.0f, 0.0f);\n\
               out_words.Store4(0, uint4(h.hit ? 1u : 0u, h.marched ? 1u : 0u, asuint(h.t), asuint(h.light.x)));\n\
             }}\n"
        )
    };
    let mut rig = Rig::new();
    let (whole, refined) = (rig.pso(&dxc(&source(""), true).0), rig.pso(&dxc(&source("#define GI_REFINE 3u\n"), true).0));
    rig.texture_in(INPUTS_AT, [32, 32], false, |_, _| [7.0; 4]);
    rig.texture_none(INPUTS_AT + 2);
    let ask = |rig: &mut Rig, pso: &ID3D12PipelineState, wall: f32| {
        rig.texture_in(DEPTH, [64, 64], false, |_, y| [if y <= 43 { 1.0 / wall } else { 0.001 }, 0.0, 0.0, 0.0]);
        rig.run(pso, [0; 8], [1, 1, 1], 1);
        (word(rig.out.1, 0), word(rig.out.1, 1), f32::from_bits(word(rig.out.1, 2)), f32::from_bits(word(rig.out.1, 3)))
    };
    let (hit, marched, t, light) = ask(&mut rig, &whole, 100.0);
    assert_eq!((hit, marched, light), (1, 1, 7.0), "taken whole: the island's light");
    assert!((t - 82.86).abs() < 0.01, "{t}");
    assert_eq!(ask(&mut rig, &refined, 100.0), (0, 1, 0.0, 0.0), "refined: the ray passed behind the island");
    let (hit, _, t, light) = ask(&mut rig, &refined, 120.0);
    assert_eq!((hit, light), (1, 7.0), "a wall it goes into");
    assert!((t - 82.86).abs() < 0.01, "{t}");
    // refl-check: only the far half of the steps is refined. Rows 55 to 57 at 45, 50 and 40 m: the 8th step (53.2 m, row
    // 56; the one before 49.1 m, over the sea) lies 3.2 m behind the 50 m surface, within its extent. Halved, the first
    // place behind is row 57's 9.6 m back, past 0.75 m: refined, it would go on to the island and miss. Near, as before.
    let near = |rig: &mut Rig, pso: &ID3D12PipelineState| {
        rig.texture_in(DEPTH, [64, 64], false, |_, y| {
            [match y { 0..=43 => 0.01, 55 => 1.0 / 45.0, 56 => 0.02, 57 => 0.025, _ => 0.001 }, 0.0, 0.0, 0.0]
        });
        rig.run(pso, [0; 8], [1, 1, 1], 1);
        (word(rig.out.1, 0), f32::from_bits(word(rig.out.1, 2)), f32::from_bits(word(rig.out.1, 3)))
    };
    for pso in [&whole, &refined] {
        let (hit, t, light) = near(&mut rig, pso);
        assert_eq!((hit, light), (1, 7.0), "a near step's hit is taken whole");
        assert!((t - 13.15).abs() < 0.01, "{t}");
    }
}

/// meter.hlsli's `nort_casc_copy`: b48d's constants copied where 191ecaed66eea3b1 has not run since,
/// left alone where it has.
#[test]
fn the_cascades_constants_are_copied_where_191e_does_not_run() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint4 tables; uint4 more; }};\n\
         {BEFORE_GI}\
         struct NortRooms {{ uint a; }};\n\
         NortRooms nort_rooms(uint table4, uint instance) {{ NortRooms r; r.a = 0u; return r; }}\n\
         bool nort_is_room(uint room) {{ return room != 0u; }}\n\
         #include \"meter.hlsli\"\n\
         [WaveSize(32)] [numthreads(32, 1, 1)] void main() {{ nort_casc_copy(tables.x, WaveGetLaneIndex()); }}\n"
    );
    const TABLE: u32 = 0x1000;
    const COPY: usize = 0xc00;
    const SEEN: usize = 0xdf8;
    const STAMP: usize = 0xdfc;
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let constants: Vec<u32> = (0..256).map(|k| 0x1000_0000 + k).collect();
    rig.buffer_in(1, true, &constants);
    rig.place(TABLE, 480, 1);
    let copied = |w: &Words| (0..126).map(|k| w.at(COPY + 4 * k)).collect::<Vec<u32>>();
    let want: Vec<u32> = (0..126).map(|k| if k < 116 { constants[k] } else { 0 }).collect();
    rig.run(&pso, [TABLE, 0, 0, 0, 0, 0, 0, 0], [1, 1, 1], 1);
    let w = rig.counts();
    assert_eq!(copied(&w), want, "the first time: 116 words and no more");
    assert_eq!((w.at(STAMP), w.at(SEEN)), (1, 1));
    // 191e copied since: its words and its stamp stay, and are taken note of.
    rig.set_counts(COPY as u32, &[7; 116]);
    rig.set_counts(STAMP as u32, &[5]);
    rig.run(&pso, [TABLE, 0, 0, 0, 0, 0, 0, 0], [1, 1, 1], 1);
    let w = rig.counts();
    assert!(copied(&w)[..116].iter().all(|v| *v == 7));
    assert_eq!((w.at(STAMP), w.at(SEEN)), (5, 5));
    // It has not run since: copied again.
    rig.run(&pso, [TABLE, 0, 0, 0, 0, 0, 0, 0], [1, 1, 1], 1);
    let w = rig.counts();
    assert_eq!(copied(&w), want);
    assert_eq!((w.at(STAMP), w.at(SEEN)), (6, 6));
}

/// b48d48f8304e5bd3 binds the rooms' openings, and its counts at u252; compiled for its meter alone
/// (`NORT_METER_ONLY`, a run with ray tracing on) it binds no openings and still counts.
#[test]
fn b48d_for_its_meter_alone_binds_no_openings() {
    let source = std::fs::read_to_string(set().join("b48d48f8304e5bd3.compute.hlsl")).expect("the file");
    let binds = |code: &[u8], kind: u32, register: u32| {
        let container = larp_shader::Container::parse(code).expect("a container");
        super::bindings(&container)
            .expect("its bindings")
            .iter()
            .any(|b| b.kind == kind && b.space == ROOT_CBV_SPACE && b.lower == register && b.upper == register)
    };
    let (ours, _) = dxc(&source, true);
    assert!(binds(&ours, 4, u32::from(SLOT_OPENINGS)) && binds(&ours, 7, u32::from(SLOT_RT_COUNTS)));
    let (meter, _) = dxc(&format!("#define NORT_METER_ONLY\n{source}"), true);
    assert!(!binds(&meter, 4, u32::from(SLOT_OPENINGS)) && binds(&meter, 7, u32::from(SLOT_RT_COUNTS)));
}

/// r87 (LARP_NORT_FLAGS bit 11 `nodayb48d` with its day gate, r88: bit 12 `shareb48d` removed; docs/topics/ray-tracing-off.md "The
/// day gate"): fill80's bits 7 and 8 are retired, their code gone; b48d reads the switch's word only when counting
/// (there the word is 0 without it: the build without the counters' buffer reads none, byte for byte the one before).
/// Bit 11 takes a room ray off the day only where the gate passes (`nort_day_gate`, read once a wave after group 0's
/// first lane latched b957's L0), and counts the rays the gate kept on the day apart (`nort_day_gated`).
#[test]
fn b48d_s_day_gate_comes_out_by_the_switch() {
    let source = std::fs::read_to_string(set().join("b48d48f8304e5bd3.compute.hlsl")).expect("the file");
    assert!(!["NOFILLB48D", "NOBEYONDB48D", "gi_unfilled", "nort_unmoved"].iter().any(|n| source.contains(n)));
    let word = format!("i32 {}, i32 undef", super::NORT_FLAGS_AT);
    let counted = dxc(&source, true).1.matches(&word[..]).count();
    // (A read a bit asked apart: r96's bits 4 and 15 made it 7.)
    assert!((2..=7).contains(&counted), "{word}: {counted}");
    assert_eq!(dxc(&source, false).1.matches(&word[..]).count(), 0, "{word}");
    let at = |text: &str| source.find(text).unwrap_or_else(|| panic!("{text}"));
    assert!(at("#include \"gi.hlsli\"") < at("#include \"flags.hlsli\""), "the word's buffer is gi.hlsli's gi_counts");
    // The gate is latched and read before any ray asks it.
    let gate = "nort_day_gate = nort_daygate(rc_cam, nort_day_none);";
    assert!(at("nort_daygate_latch(rc_cam);") < at(gate) && at(gate) < at("rc_seenday(rc, nort_flag(NORT_FLAG_SEENDAY),"));
    assert!(at(gate) < at("nort_day_off = nort_day_asked && nort_day_gate;"));
    // The day rays' lookup beyond is unconditional again (as before fill80), the fill too.
    let moves = at("if (nort_out && rc.valid && rc_inside && (rc_day_share(rc.sky) > max(gi_jitter(_198, _199), 0.01f)))");
    assert!(moves < at("nort_from = nort_beyond(") && at("nort_from = nort_beyond(") < at("nort_moved = true;"));
    // r95: the day ray's own steps are roomcells.hlsli's rc_day_ray (the card tests run it), called once.
    assert_eq!(source.matches("rc_day_ray(rc, gi_ctx, nort_day, _875,").count(), 1);
    let cells = std::fs::read_to_string(set().join("roomcells.hlsli")).expect("roomcells.hlsli");
    assert!(cells.contains("bool can = !(scale == 0.0f);\n    bool keeps = day && moved && can;"));
    assert!(source.contains(": ((gi_filled || gi_in) ? gi_filling : (gi_blocked ? float3(0.0f, 0.0f, 0.0f) : gi_title)));"));
}

/// What CS_Alpha_Schedule (aab1b3c7248ee5de) wrote over a made-up view.
struct Schedule {
    /// The volume: -1 culled, -2 lit from the primary probes, 0 (untouched) on the list.
    cells: Vec<f32>,
    /// The other words a cell is given: one a cell, then three.
    words: Vec<u32>,
    /// The list, sorted, and its length as the program counts it.
    list: Vec<u32>,
    listed: u32,
    counts: Words,
}

const GRID: [u32; 3] = [16, 16, 8];

/// The scene's device depth our schedule reads (t241), a texel per column and row of cells: 0
/// where the sky lies behind.
#[derive(Clone, Copy)]
enum Depth {
    None,
    Of(fn(u32, u32) -> f32),
}

/// A dispatch of `code` over [`GRID`] cells: a camera looking along z, depths of 100 and 2 by
/// turns of a quarter of the picture's width, one level of probe entries 8 x 8 x 4 with entries on
/// the left (`everywhere`: in every place, none marked). `camera`: the camera's word; `map`: the room
/// map's words; `depth`: the scene's depth. The cells of slices 0 and 1 (middles 0.19 m and 0.68 m)
/// look up the level's entries of x 3 and 4, which only `everywhere` has.
fn schedule(code: &[u8], camera: u32, map: &[u32; 256], depth: Depth, everywhere: bool) -> Schedule {
    schedule_facing(code, camera, map, depth, everywhere, None)
}

/// room73: the day bins' words that hold the facade (roommap.hlsli ROOM_FACADE_AT: bank 0 of each of the 512 bins, 80
/// bytes apart) all at view depth `z`, written in pieces the upload buffer holds.
fn set_facade(rig: &mut Rig, z: f32) {
    const AT: u32 = 0x411c0;
    let words: Vec<u32> = (0..512 * 20).map(|k| if k % 20 == 11 { z.to_bits() } else { 0 }).collect();
    for (n, piece) in words.chunks(1000).enumerate() {
        rig.set_counts(AT + 4000 * n as u32, piece);
    }
}

/// [`schedule`] with the facade (room73) at `facade` metres over the whole picture.
fn schedule_facing(code: &[u8], camera: u32, map: &[u32; 256], depth: Depth, everywhere: bool, facade: Option<f32>) -> Schedule {
    let mut rig = Rig::new();
    if let Some(z) = facade {
        set_facade(&mut rig, z);
    }
    let texels = |rig: &mut Rig, slot: u32, d: fn(u32, u32) -> f32| rig.texture_in(slot, [GRID[0], GRID[1]], false, |x, y| [d(x, y), 0.0, 0.0, 0.0]);
    match depth {
        Depth::None => rig.texture_none(DEPTH),
        Depth::Of(d) => texels(&mut rig, DEPTH, d),
    };
    let (a, b) = (0u32, 0x1000u32);
    let cells = GRID[0] * GRID[1] * GRID[2];
    let mut constants = vec![0u32; 512];
    for (byte, w) in [
        (1004, GRID[0]),
        (1008, GRID[1]),
        (1012, GRID[2]),
        // A slice's distance: 2^(0.5 k) - 1.
        (1016, 1.0f32.to_bits()),
        (1020, 0.5f32.to_bits()),
        // The level: 8 x 8 x 4 entries over -10 to 10 m.
        (1032, 8),
        (1036, 4),
        (1212, 0.1f32.to_bits()),
        (1292, 0.1f32.to_bits()),
        (1420, 8),
        (1424, 4),
        (1836, 1),
    ] {
        constants[byte / 4] = w;
    }
    rig.buffer_in(1, true, &constants);
    rig.place(a, 640, 1);
    // By rows, not columns: the lit cells lie in the picture's left columns, which read one texel column
    // (refl77, the card run of round 77: 0 of 252 sent at 60 m with the depth by columns).
    rig.texture_in(2, [4, 4], false, |_, y| [0.0, if y % 2 == 0 { 100.0 } else { 2.0 }, 0.0, 0.0]);
    rig.place(a, 1856, 2);
    // Entries: none on the right; on the left some marked (bit 31), which the title takes either way.
    let entries: Vec<u32> = (0..8 * 8 * 4u32)
        .map(|i| {
            if everywhere {
                0x0000_0100 + i
            } else if i / 32 >= 3 {
                u32::MAX
            } else if i % 7 == 0 {
                0x8000_0001
            } else {
                0x0000_0100 + i
            }
        })
        .collect();
    rig.buffer_in(3, false, &entries);
    rig.place(a, 1184, 3);
    let mut view = vec![0u32; 64];
    for byte in [16, 32, 48] {
        view[byte / 4] = 1.0f32.to_bits();
    }
    rig.buffer_in(4, true, &view);
    rig.place(b, 0, 4);
    let first = rig.buffer_out(5, false, cells);
    rig.place(b, 96, 5);
    let three = rig.buffer_out(6, false, 3 * cells);
    rig.place(b, 32, 6);
    let list = rig.buffer_out(7, false, cells);
    rig.place(b, 64, 7);
    let volume = rig.texture_out(8, GRID);
    rig.place(b, 160, 8);
    let counter = rig.buffer_out(9, true, 64);
    rig.place(b, 128, 9);
    rig.set_counts(CAMERA, &[camera]);
    rig.set_counts(MAP, map);

    let pso = rig.pso(code);
    rig.run(&pso, [0, 0, 0, 0, a, b, 0, 0], [GRID[0] / 4, GRID[1] / 4, GRID[2] / 2], 1);
    let got = rig.read(&volume, GRID).into_iter().map(f32::from_bits).collect();
    let listed = word(counter, 21);
    assert!(listed <= cells, "{listed} on the list");
    let mut list: Vec<u32> = (0..listed as usize).map(|k| word(list, k)).collect();
    list.sort_unstable();
    let words = (0..cells as usize).map(|k| word(first, k)).chain((0..3 * cells as usize).map(|k| word(three, k))).collect();
    Schedule { cells: got, words, list, listed, counts: rig.counts() }
}

/// aab1b3c7248ee5de: the title's own schedule with the map clear or the camera outside, word for
/// word; with the camera in a room, the cells the title gives the primary probes (-2) are on the
/// list instead where the map says a room's surface lies behind, or where the cell's slice middle
/// lies within NORT_NEAR_ROOM (1 m) of the camera whatever the map says (roommap.hlsli: what Jason
/// holds; slices 0 and 1 here), unless the scene's depth (t241) is the sky's 0 at the
/// cell's middle (blocks58: those keep -2), and nothing else differs. The counters say the same.
/// room73: with the camera outside, a room's tile's cells beyond the facade go on the list the same way.
/// (On the card: the program needs waves of 32.)
#[test]
fn a_room_s_see_through_cells_go_on_the_list() {
    let (title, ours) = (file("aab1b3c7248ee5de", false).0, file("aab1b3c7248ee5de", true).0);
    let (outside, room) = (0x8000_1fff, 0xc000_0005);
    let (clear, all) = ([0u32; 256], [u32::MAX; 256]);
    // The left eighth of the picture: half of the first word of each row's four, the cells of columns 0 and 1.
    let eighth: [u32; 256] = std::array::from_fn(|i| if i % 4 == 0 { 0x0000_ffff } else { 0 });
    // The map's bit for a cell: the tile its middle lies in (128 x 64 tiles over 16 x 16 cells).
    let before_a_room = |map: &[u32; 256], i: usize| {
        let (x, y) = (8 * (i % 16) + 4, 4 * (i / 16 % 16) + 2);
        map[4 * y + x / 32] >> (x % 32) & 1 != 0
    };
    // Within 1 m of the camera: slices 0 and 1 (middles 2^(0.5 (k + 0.5)) - 1 = 0.19 m and 0.68 m; slice 2's 1.38 m).
    let near_the_camera = |i: usize| i / 256 < 2;

    let of = |s: &Schedule, v: f32| s.cells.iter().filter(|c| **c == v).count() as u64;
    let references = [schedule(&title, room, &all, Depth::None, false), schedule(&title, room, &all, Depth::None, true)];
    for (k, reference) in references.iter().enumerate() {
        let (culled, lit) = (of(reference, -1.0), of(reference, -2.0));
        let total = reference.cells.len() as u64;
        assert_eq!(u64::from(reference.listed), total - culled - lit, "reference {k}");
        assert!(k == 1 || (culled > 100 && lit > 100 && reference.listed > 100), "{culled} culled, {lit} lit, {} listed", reference.listed);
        assert!(reference.counts.sum(0x740) == 0, "the title's counts nothing");
    }
    // The near cases need cells near the camera the title gives the probes: the level's entries everywhere has them.
    let near_lit = (0..references[1].cells.len()).filter(|&i| near_the_camera(i) && references[1].cells[i] == -2.0).count();
    let far_lit = (0..references[1].cells.len()).filter(|&i| !near_the_camera(i) && references[1].cells[i] == -2.0).count();
    assert!(near_lit > 0 && far_lit > 0, "{near_lit} cells near the camera, {far_lit} farther, lit from the probes");
    let place = |i: usize| ((i as u32 / 16 / 16) << 20) | ((i as u32 / 16 % 16) << 10) | (i as u32 % 16);

    // The sky behind the left eighth (columns 0 and 1), or behind all; a near wall elsewhere.
    let (left_sky, sky, wall): (fn(u32, u32) -> f32, fn(u32, u32) -> f32, fn(u32, u32) -> f32) =
        (|x, _| if x < 2 { 0.0 } else { 0.5 }, |_, _| 0.0, |_, _| 0.5);
    let sky_behind = |depth: Depth, i: usize| match depth {
        Depth::None => false,
        Depth::Of(d) => d((i % 16) as u32, (i / 16 % 16) as u32) == 0.0,
    };
    for (what, camera, map, depth, everywhere) in [
        ("the map clear", room, &clear, Depth::None, false),
        ("the camera outside", outside, &all, Depth::None, false),
        ("no word of the camera, no share", 0, &all, Depth::None, false),
        ("the left eighth's tiles", room, &eighth, Depth::None, false),
        ("every tile", room, &all, Depth::None, false),
        ("every tile, a wall behind all", room, &all, Depth::Of(wall), false),
        ("every tile, the sky behind the left eighth", room, &all, Depth::Of(left_sky), false),
        ("the left eighth's tiles, the sky behind all", room, &eighth, Depth::Of(sky), false),
        ("the camera outside, the sky behind all", outside, &all, Depth::Of(sky), false),
        ("near the camera, the map clear", room, &clear, Depth::None, true),
        ("near the camera, a wall behind all", room, &clear, Depth::Of(wall), true),
        ("near the camera, the sky behind all", room, &clear, Depth::Of(sky), true),
        ("near the camera, the camera outside", outside, &clear, Depth::None, true),
        ("near the camera, every tile", room, &all, Depth::None, true),
    ] {
        let reference = &references[usize::from(everywhere)];
        let (culled, lit) = (of(reference, -1.0), of(reference, -2.0));
        let total = reference.cells.len() as u64;
        let got = schedule(&ours, camera, map, depth, everywhere);
        // The cells the title lights before a tile of the map, or near the camera, with the camera in a room; this run
        // sends those without the sky behind them and keeps the rest at -2.
        let tile: Vec<usize> = (0..reference.cells.len())
            .filter(|&i| reference.cells[i] == -2.0 && camera == room && (before_a_room(map, i) || near_the_camera(i)))
            .collect();
        let sent: Vec<usize> = tile.iter().copied().filter(|&i| !sky_behind(depth, i)).collect();
        let kept = (tile.len() - sent.len()) as u64;
        let cells: Vec<f32> = (0..reference.cells.len()).map(|i| if sent.contains(&i) { 0.0 } else { reference.cells[i] }).collect();
        assert!(got.cells == cells, "{what}: the volume");
        let mut list = reference.list.clone();
        list.extend(sent.iter().map(|&i| place(i)));
        list.sort_unstable();
        assert!(got.list == list, "{what}: the list, {} for {}", got.list.len(), list.len());
        if sent.is_empty() {
            assert!(got.words == reference.words, "{what}: the cells' words");
        }
        let n = sent.len() as u64;
        let sums: Vec<u64> = (0..5).map(|k| got.counts.sum(0x740 + 8 * k)).collect();
        assert_eq!(sums, [total - culled, lit - n, u64::from(got.listed), n, kept], "{what}: visible probe_lit listed room_sent room_sky");
        match what {
            "every tile" | "every tile, a wall behind all" | "near the camera, every tile" => {
                assert_eq!((n, of(&got, -2.0)), (lit, 0), "{what}: none is left to the probes")
            }
            "the left eighth's tiles" => assert!(n > 0 && n < lit, "{n} of {lit}"),
            "near the camera, the map clear" | "near the camera, a wall behind all" => {
                assert_eq!(n, near_lit as u64, "{what}: the near ones alone, whatever their tile");
                assert!(n > 0 && n < lit && kept == 0, "{what}: {n} of {lit}");
            }
            "near the camera, the sky behind all" => {
                assert!(n == 0 && kept == near_lit as u64, "{what}: {n} sent, {kept} kept of {near_lit}");
                assert!(got.cells == reference.cells, "{what}: the title's volume");
            }
            w if w.starts_with("every tile, the sky") => assert!(kept > 0 && n > 0 && n + kept == lit, "{what}: {n} sent, {kept} kept of {lit}"),
            "the left eighth's tiles, the sky behind all" => {
                assert!(n == 0 && kept > 0 && kept < lit, "{what}: {n} sent, {kept} kept of {lit}");
                assert!(got.cells == reference.cells, "{what}: the title's volume");
            }
            _ => assert_eq!((n, kept), (0, 0), "{what}"),
        }
    }

    // room73: the camera outside, the facade (roommap.hlsli room_beyond_facade) 1 m off over the picture: the cells the
    // title lights before a room's tile and beyond it by 0.5 m and a tenth of their depth (slices 3 on: middle 2.36 m
    // against 1.5 m; slice 2's 1.38 m is not) go on the list as from inside, unless the sky lies behind; a facade 50 m
    // off, or none (above), sends none.
    let beyond = |i: usize| {
        let m = 2f32.powf(0.5 * ((i / 256) as f32 + 0.5)) - 1.0;
        m > 1.0 + 0.5f32.max(0.1 * m)
    };
    let reference = &references[0];
    let (culled, lit) = (of(reference, -1.0), of(reference, -2.0));
    let total = reference.cells.len() as u64;
    for (what, map, depth, facade) in [
        ("from outside, every tile", &all, Depth::None, 1.0),
        ("from outside, the left eighth's tiles", &eighth, Depth::None, 1.0),
        ("from outside, every tile, the sky behind the left eighth", &all, Depth::Of(left_sky), 1.0),
        ("from outside, the map clear", &clear, Depth::None, 1.0),
        ("from outside, every tile, the facade far", &all, Depth::None, 50.0),
    ] {
        let got = schedule_facing(&ours, outside, map, depth, false, Some(facade));
        let tile: Vec<usize> = (0..reference.cells.len())
            .filter(|&i| reference.cells[i] == -2.0 && facade < 2.0 && before_a_room(map, i) && beyond(i))
            .collect();
        let sent: Vec<usize> = tile.iter().copied().filter(|&i| !sky_behind(depth, i)).collect();
        let kept = (tile.len() - sent.len()) as u64;
        let cells: Vec<f32> = (0..reference.cells.len()).map(|i| if sent.contains(&i) { 0.0 } else { reference.cells[i] }).collect();
        assert!(got.cells == cells, "{what}: the volume");
        let mut list = reference.list.clone();
        list.extend(sent.iter().map(|&i| place(i)));
        list.sort_unstable();
        assert!(got.list == list, "{what}: the list, {} for {}", got.list.len(), list.len());
        let n = sent.len() as u64;
        let sums: Vec<u64> = (0..5).map(|k| got.counts.sum(0x740 + 8 * k)).collect();
        assert_eq!(sums, [total - culled, lit - n, u64::from(got.listed), n, kept], "{what}: visible probe_lit listed room_sent room_sky");
        match what {
            "from outside, every tile" => {
                assert!(n > 0 && n < lit, "{what}: {n} of {lit}");
                assert!((0..reference.cells.len()).all(|i| i / 256 >= 3 || got.cells[i] == reference.cells[i]), "{what}: slices 0-2 the title's");
            }
            "from outside, the left eighth's tiles" | "from outside, every tile, the sky behind the left eighth" => {
                assert!(n > 0 && n < lit, "{what}: {n} of {lit}")
            }
            _ => assert!(n == 0 && kept == 0 && got.cells == reference.cells, "{what}"),
        }
    }

    // refl77 (roommap.hlsli `room_by_depth`): the camera in a room and the room's depth kept (the facade's words negated,
    // water76), the scene behind a cell (table +0x740 .y: 100 and 2 m by quarters) is judged by its own depth, not the
    // map's tile: a room 1 m deep sends none on a map of all rooms' tiles (2 m and more lie beyond it); a room 1000 m
    // deep sends every one the title lights on a clear map; 60 m deep, some and not all (the near quarters' 2 m within,
    // the far ones' 100 m beyond; a sample between them within as it is under 66 m). No room's pixel there (-0: him or the
    // bay filled the tile) tells nothing: the map's tiles decide, every one sent (refl77-check). Fails before refl77
    // (all, none, none; the last as before).
    for (what, map, inner) in [
        ("a room 1 m deep", &all, -1.0f32),
        ("a deep room", &clear, -1000.0),
        ("a room 60 m deep", &clear, -60.0),
        ("no room's pixel", &all, -0.0),
    ] {
        let got = schedule_facing(&ours, room, map, Depth::None, false, Some(inner));
        let n = got.counts.sum(0x740 + 24);
        match what {
            "a room 1 m deep" => assert!(n == 0 && got.cells == reference.cells, "{what}: {n} sent"),
            "no room's pixel" => assert!(n == lit && of(&got, -2.0) == 0, "{what}: {n} of {lit}"),
            "a deep room" => assert!(n == lit && of(&got, -2.0) == 0, "{what}: {n} of {lit}"),
            _ => assert!(n > 0 && n < lit && n + of(&got, -2.0) == lit, "{what}: {n} of {lit}"),
        }
    }
}

/// Near the camera in a room (`docs/topics/ray-tracing-off.md` "Indoors"; roommap.hlsli `NORT_NEAR_ROOM`).
/// 36f0's tint scale of a near missed cell (gi.hlsli `nort_near_tint`): its own light over the sky's,
/// the light beside it where its own is not known, toward 1 as open as that light says (as a cell off a
/// room's tile with its light known), at most 1; -1 (the other rules) not near, no sky's
/// light yet, or neither light known. 06bb's room tile (`gi_in_room_tile`): nearer than 1 m a
/// surface is in the camera's room whatever the map says; farther, and with the camera outside, the map.
#[test]
fn what_jason_holds_is_in_his_room() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint near; float own; float beside; float sky; float z; uint2 none; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         [numthreads(1, 1, 1)] void main() {{\n\
           if (op == 0u) {{ out_words.Store(0, asuint(nort_near_tint(near != 0u, own, beside, sky))); }}\n\
           if (op == 1u) {{\n\
             GiCtx c = (GiCtx)0;\n\
             c.valid = true;\n\
             c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
             c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
             c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
             out_words.Store(0, gi_in_room_tile(c, float3(0.0f, 0.0f, z)) ? 1u : 2u);\n\
           }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let run = |rig: &mut Rig, op: u32, near: u32, own: f32, beside: f32, sky: f32, z: f32| {
        rig.run(&pso, [op, near, own.to_bits(), beside.to_bits(), sky.to_bits(), z.to_bits(), 0, 0], [1, 1, 1], 1);
        word(rig.out.1, 0)
    };
    let tint = |rig: &mut Rig, n: bool, own: f32, beside: f32, sky: f32| f32::from_bits(run(rig, 0, u32::from(n), own, beside, sky, 0.0));
    let tile = |rig: &mut Rig, z: f32| match run(rig, 1, 0, 0.0, 0.0, 0.0, z) {
        1 => true,
        2 => false,
        w => panic!("{w}"),
    };
    // By day (the sky 20 times the light behind): its own light over the sky's; that beside it where its own is not known.
    assert!(near(tint(&mut rig, true, 50.0, 30.0, 1000.0), 0.05, 1e-5));
    assert!(near(tint(&mut rig, true, 0.0, 30.0, 1000.0), 0.03, 1e-5));
    assert!(near(tint(&mut rig, true, f32::NAN, 30.0, 1000.0), 0.03, 1e-5), "its own light not a number: that beside it");
    // At night (the sky darker than the room): the sky's, no more.
    assert_eq!(tint(&mut rig, true, 0.3, 0.2, 0.01), 1.0);
    // Open (0.3 of the sky's, over GI_OPEN_LOW): toward 1 as a cell off a room's tile with its light known, so a near
    // cell that kept its light before keeps the same: 0.3 + 0.7 smoothstep(0.10, 0.35, 0.3) = 0.9272.
    assert!(near(tint(&mut rig, true, 300.0, 30.0, 1000.0), 0.9272, 1e-4));
    assert_eq!(tint(&mut rig, false, 50.0, 30.0, 1000.0), -1.0, "not near");
    assert_eq!(tint(&mut rig, true, 50.0, 30.0, 0.0), -1.0, "no sky's light yet");
    assert_eq!(tint(&mut rig, true, 50.0, 30.0, f32::NAN), -1.0, "the sky's light not a number");
    assert_eq!(tint(&mut rig, true, 0.0, 0.0, 1000.0), -1.0, "neither light known");

    rig.set_counts(MAP, &[0; 256]);
    rig.set_counts(CAMERA, &[0xc000_0005]);
    assert!(tile(&mut rig, 0.45), "what he holds, the map clear");
    assert!(tile(&mut rig, 0.99), "just within 1 m");
    assert!(!tile(&mut rig, 1.5), "farther, the map clear");
    assert!(!tile(&mut rig, -0.2), "behind the camera");
    rig.set_counts(MAP, &[u32::MAX; 256]);
    assert!(tile(&mut rig, 1.5), "farther, a room's tile");
    rig.set_counts(MAP, &[0; 256]);
    rig.set_counts(CAMERA, &[0x8000_1fff]);
    assert!(!tile(&mut rig, 0.45), "the camera outside, the map clear: near is no room of its own");
    // floor71: the camera on the deck, the room's floor through the door. Its tile decides, not the camera's room (the
    // gate gave it the sky by its light, and where he had just stood, by his).
    rig.set_counts(MAP, &[u32::MAX; 256]);
    assert!(tile(&mut rig, 1.5), "the camera outside, a room's tile");
    assert!(tile(&mut rig, 0.45), "the camera outside, a room's tile near it");
    rig.set_counts(CAMERA, &[0]);
    assert!(tile(&mut rig, 1.5), "no word of the camera, no share: a room's tile");
    // 06bb judges a surface by its own bounce light (gi_guide's place beside on another surface, else none: the test above
    // `the_last_frame_s_light_is_taken_of_the_same_surface_only`), and a room's surface with none takes the room's mean, never the sky
    // (unless it is open: over the depth buffer, the camera outside; refl72).
    let code = std::fs::read_to_string(set().join("06bb6e728c7c99bf.compute.hlsl")).expect("the file");
    assert_eq!(code.matches("gi_guide(gi_ctx, float3(_792, _797, _800), true, gi_own, gi_young)").count(), 1);
    // r87: r86's bit 14 (young06bb: no effect on the doorway's trail in c3nort87walk) is removed: no young test.
    assert!(!["gi_young_room", "gi_guide_frames", "YOUNG06BB"].iter().any(|n| code.contains(n)));
    assert_eq!(code.matches("bool gi_roomed = gi_tile && gi_tests() && !gi_hit.hit && !gi_hit.sky && !gi_known && (gi_open < 1.0f);").count(), 1);
    // A pane in front of the depth buffer (gi_front) seen from outside is not the room its tile tells of (shop windows),
    // unless it lies beyond the facade (room73: `a_room_s_glass_seen_from_outside_is_judged_from_inside`).
    // The room: the pixel's instance this frame (refl72: `a_pixel_s_room_is_its_instance_s`).
    assert_eq!(code.matches("bool gi_px_room = gi_in_room_px(gi_ctx, float3(_792, _797, _800), gi_over, gi_cam, gi_tile_map, gi_by_instance);").count(), 1);
    assert_eq!(code.matches("bool gi_tile = gi_px_room && (gi_cam || !gi_front || gi_glass_in);").count(), 1);
    assert_eq!(code.matches("float gi_open = gi_open_of(gi_tile, gi_cam || gi_glass_in, gi_over, gi_open_by_light);").count(), 1);
}

/// b0095eb50222e808: the last step of the title's white balance gives the same texels with our
/// store as without, and the word for the other programs is its constants' (bytes 0xc0 and 0xc4);
/// a step before the last (byte 0x8c not set) stores none, whatever its constants hold.
#[test]
fn the_white_balance_s_last_step_says_where_the_camera_is() {
    let (title, ours) = (file("b0095eb50222e808", false).0, file("b0095eb50222e808", true).0);
    let run = |code: &[u8], last: bool, inside: u32, room: u32| {
        let mut rig = Rig::new();
        let (a, b) = (0u32, 0x1000u32);
        let mut pass = vec![0u32; 64];
        for (byte, w) in [
            (56, 16.0f32.to_bits()),
            (60, 16.0f32.to_bits()),
            (140, u32::from(last)),
            (144, 1),
            (148, 0.1f32.to_bits()),
            (152, 0.5f32.to_bits()),
            (192, inside),
            (196, room),
        ] {
            pass[byte / 4] = w;
        }
        rig.buffer_in(1, true, &pass);
        rig.place(b, 96, 1);
        // The picture's average so far, its count in w.
        rig.texture_in(2, [16, 16], false, |x, y| [0.2 + 0.01 * x as f32, 0.3, 0.1 + 0.02 * y as f32, 1.0]);
        rig.place(b, 0, 2);
        rig.texture_in(3, [2, 2], false, |x, y| [5000.0 + 1000.0 * x as f32, 0.01 * y as f32, 0.0, 0.0]);
        rig.place(b, 32, 3);
        let out = rig.texture_out(4, [2, 2, 1]);
        rig.place(b, 64, 4);
        // Exposure 1; the camera outside every level of the probes (one, all its coordinates 2).
        rig.buffer_in(5, true, &[1.0f32.to_bits(); 64]);
        rig.place(a, 128, 5);
        let mut world = vec![0u32; 1024];
        for (byte, w) in [(1200, 2.0f32.to_bits()), (1204, 2.0f32.to_bits()), (1208, 2.0f32.to_bits()), (1836, 1), (1996, 0.5f32.to_bits()), (2000, 0.5f32.to_bits())] {
            world[byte / 4] = w;
        }
        rig.buffer_in(6, true, &world);
        rig.place(a, 160, 6);
        rig.texture_in(7, [2, 2], true, |_, _| [0.4, 0.5, 0.7, 1.0]);
        rig.place(a, 448, 7);
        rig.buffer_in(8, false, &[u32::MAX; 64]);
        rig.place(a, 288, 8);
        rig.texture_in(9, [2, 2], false, |_, _| [0.0; 4]);
        rig.place(a, 320, 9);
        rig.buffer_in(10, true, &[0; 64]);
        rig.place(a, 96, 10);
        let pso = rig.pso(code);
        rig.run(&pso, [0, 0, 0, 0, a, b, 0, 0], [1, 1, 1], 1);
        (rig.read(&out, [2, 2, 1]), rig.counts())
    };
    for (what, last, inside, room, stored, sums) in [
        ("a step before the last", false, 7, 9, 0, [0, 0, 0, 0]),
        ("outside", true, 0, 8191, 0x8000_1fff, [1, 0, 1, 0]),
        ("in room 5", true, 1, 5, 0xc000_0005, [1, 1, 0, 0]),
        ("in a doorway", true, 1, 8191, 0xc000_1fff, [1, 0, 0, 0]),
    ] {
        let (want, untouched) = run(&title, last, inside, room);
        let (got, counts) = run(&ours, last, inside, room);
        assert!(want.iter().any(|w| *w != 0), "{what}: the step wrote something");
        // (To a hundred-thousandth: the driver may fuse the two programs' sums differently.)
        let near = |a: u32, b: u32| {
            let (x, y) = (f32::from_bits(a), f32::from_bits(b));
            a == b || (x - y).abs() <= 1e-5 * x.abs().max(y.abs())
        };
        assert!(got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| near(*a, *b)), "{what}: the texels {got:x?} for {want:x?}");
        assert!(untouched.0.iter().all(|w| *w == 0), "{what}: without our change nothing is stored");
        assert_eq!(counts.at(CAMERA as usize), stored, "{what}: the camera's word");
        let seen: Vec<u64> = (0..4).map(|k| counts.sum(0x768 + 8 * k)).collect();
        assert_eq!(seen, sums, "{what}: dispatches camera_room camera_outside, b48d's fills_unlearnt");
    }
}

// ---- The rooms' cells (roomcells.hlsli), by the program roomcells_test.hlsl: one dispatch is one step of a frame.

impl Rig {
    /// The words behind the openings, as `openings.rs` `step` makes them.
    fn set_tail(&self, n: u32, hold: u32, far: u32, eye: [f32; 3]) {
        write(self.openings.1, 1552 / 4, &[n, hold, far, 1, eye[0].to_bits(), eye[1].to_bits(), eye[2].to_bits(), 0]);
    }
}

/// A frame of the rooms' cells: what its pixels put and what the pass is told.
#[derive(Clone, Copy)]
struct Step {
    room: u32,
    /// The first of ten places in a row along x, in the world.
    at: [f32; 2],
    /// Light before the store scale: of the first three places, of the others; the outside's.
    lamp: f32,
    light: f32,
    sky: f32,
    /// Word 0 of the exposure constants (word 1 is one over it).
    decode: f32,
    hold: u32,
    /// Binds still held after a far cut (openings.rs FAR): word 2 of the tail.
    far: u32,
    eye: [f32; 3],
    /// Bit 8: the camera outside; bit 9: in another interior; [`FLOOR`]; [`SEES`]; bit 12 (op 6): the camera looks west;
    /// bit 13: the pixels' instance has a portal; op 3 (sky74): [`SUNLIT`], the view's way [`WEST`], [`NORTH`], [`SOUTH`].
    flags: u32,
    cells: u32,
    rows: u32,
}

const A: [f32; 2] = [100.5, 50.5];
const B: [f32; 2] = [100.5, 54.5];
/// The surfaces face up, not east. The camera looks along +y, at what [`Cells::depth`] says.
const FLOOR: u32 = 1024;
const SEES: u32 = 2048;
const NOON: f32 = 4500.0;
const EVENING: f32 = 0.3;
/// sky74, op 3: the camera's upward rays fan over half the compass about 20 degrees north of east, else of one of these
/// (turned on as far: the fan's edges inside the dome's sectors); the sky is brighter towards the east (a sun:
/// 2^(0.5 cos(way) + 0.4 z) times `sky`).
const WEST: u32 = 4096;
const NORTH: u32 = 32768;
const SOUTH: u32 = WEST | NORTH;
const SUNLIT: u32 = 16384;
/// dome76, op 3 with the camera inside: one half of the fan's rays twice over and twice as bright, the other half half as
/// bright, by the frame's parity (bit 13: with the camera outside op 0's portal, and no tint).
const TINTED: u32 = 8192;
/// r94: the switch's bit 7 (daycells), every op.
const DAYCELLS: u32 = 1 << 31;

/// The sky dome's words (roomcells.hlsli rc_dome_at(0): RC_DAY_AT + 12), 80 bytes apart: 128 sums, 128 counts, 128 kept.
const DOME_AT: u32 = 0x411c0 + 12;

/// The dome's sectors the east fan's rays fall in (op 3's lanes 8-31; rc_dome_bin): 10-25.
fn east_sectors() -> Vec<u32> {
    let pi = std::f32::consts::PI;
    (8..32u32)
        .map(|lane| {
            let way = 20f32.to_radians() + ((lane as f32 - 7.5) / 24.0 - 0.5) * pi;
            ((way.sin().atan2(way.cos()) * (0.5 / pi) + 0.5) * 32.0) as u32
        })
        .collect()
}

impl Step {
    const fn new(at: [f32; 2], light: f32, lamp: f32, sky: f32, decode: f32) -> Step {
        Step { room: 0x123, at, lamp, light, sky, decode, hold: 0, far: 0, eye: [0.0, 0.0, 10.0], flags: 0, cells: 10, rows: 1 }
    }
}

struct Cells {
    rig: Rig,
    pso: ID3D12PipelineState,
    n: u32,
    /// Flags every op has beside its step's ([`DAYCELLS`]).
    bits: u32,
}

impl Cells {
    fn new() -> Cells {
        Cells::with(0)
    }

    fn with(bits: u32) -> Cells {
        let rig = Rig::new();
        let pso = rig.pso(&dxc(include_str!("roomcells_test.hlsl"), true).0);
        Cells { rig, pso, n: 0, bits }
    }

    fn op(&mut self, op: u32, s: &Step, groups: u32) {
        let at = [s.at[0] - s.eye[0], s.at[1] - s.eye[1]];
        let user = [op | s.flags | self.bits | s.cells << 16, s.room, at[0].to_bits(), at[1].to_bits(), (s.light / s.decode).to_bits(),
            (s.lamp / s.decode).to_bits(), s.decode.to_bits(), s.sky.to_bits()];
        let pso = self.pso.clone();
        self.rig.run(&pso, user, [groups, 1, 1], 1);
    }

    fn frames(&mut self, s: Step, times: u32) {
        for _ in 0..times {
            self.n += 1;
            self.rig.set_tail(self.n, s.hold, s.far, s.eye);
            // (16 groups: each lane's way 4 rays in each of the dome's 4 bands, a sector of 11.25 degrees one or two
            // lanes' ways: 4 or 8 rays in each dome bin the view's fan covers; RC_DOME_LEAST is 4.)
            self.op(3, &s, 16);
            self.op(1, &s, 32);
            self.op(0, &s, s.rows);
        }
    }

    /// The outside's light the next frame takes (rc_frame's; the ray op's word 4).
    fn outside(&mut self, s: &Step) -> f32 {
        self.ray(s, 0.0);
        f32::from_bits(word(self.rig.out.1, 4))
    }

    /// The light a ray from 8 m east of `s.at` (its first place at x + `x`) towards -x takes, and the room's.
    fn ray(&mut self, s: &Step, x: f32) -> (Option<f32>, Option<f32>) {
        let mut from = *s;
        from.at[0] += x;
        self.rig.set_tail(self.n + 1, 0, 0, s.eye);
        self.op(2, &from, 1);
        let w = |k: usize| word(self.rig.out.1, k);
        ((w(0) == 1).then(|| f32::from_bits(w(1))), (w(2) == 1).then(|| f32::from_bits(w(3))))
    }

    /// [`Cells::ray`]'s cell, and whether it was one never lit by day that gave less than half of its own light.
    fn fill(&mut self, s: &Step, x: f32) -> (f32, bool) {
        let l = self.ray(s, x).0.expect("a cell");
        (l, word(self.rig.out.1, 8) == 1)
    }

    /// What the camera sees stands this far off, over the whole picture.
    fn depth(&mut self, metres: f32) {
        self.rig.texture_in(DEPTH, [16, 16], false, |_, _| [1.0 / metres, 0.0, 0.0, 0.0]);
    }

    /// The sum `k` of roomcells.hlsli (RC_*), and a room's slot: its cells and its light.
    fn sum(&mut self, k: usize) -> u64 {
        let c = self.rig.counts().0;
        u64::from(c[(0x788 + 8 * k) / 4]) | u64::from(c[(0x788 + 8 * k) / 4 + 1]) << 32
    }

    /// The sky dome's kept light by bin (roomcells.hlsli rc_dome_at(2 x RC_DOME + k): log2 + 20).
    fn dome(&mut self) -> Vec<f32> {
        // (Past COUNTS_BYTES, all that `Rig::counts` reads and all its copy holds: each bin's word into a place of its own.)
        for k in 0..128u64 {
            // SAFETY: an open list, live buffers: 4 bytes of the state's STATE_BYTES, the first 512 of the copy's COUNTS_BYTES.
            unsafe { self.rig.card.list.CopyBufferRegion(&self.rig.back.0, 4 * k, &self.rig.counts, u64::from(DOME_AT) + 80 * (256 + k), 4) };
        }
        self.rig.card.run();
        (0..128).map(|k| f32::from_bits(word(self.rig.back.1, k))).collect()
    }

    /// dome_rail_x1024 (b48d's word 24, RC_DOME_RAIL_AT): what the rail moved the dome's bins out of view by.
    fn dome_rail(&mut self) -> u64 {
        let c = self.rig.counts().0;
        u64::from(c[0xc0 / 4]) | (u64::from(c[0xc0 / 4 + 1]) << 32)
    }

    fn room(&mut self, room: u32) -> (u32, f32) {
        let c = self.rig.counts().0;
        let at = (0xe00 + 16 * (room as usize & 31)) / 4;
        if c[at] & 8191 == room { (c[at] >> 13 & 2047, super::half(c[at + 1] as u16)) } else { (0, 0.0) }
    }
}

fn near(a: f32, b: f32, share: f32) -> bool {
    (a / b - 1.0).abs() <= share
}

/// The light of a room does not follow the view, nor the exposure; a lamp put out in view does go out.
#[test]
fn a_room_s_light_stays_when_the_view_changes() {
    let mut c = Cells::new();
    for k in 0..32 {
        c.frames(Step::new(A, 0.02, 0.02, EVENING, if k % 2 == 0 { 1.0 } else { 25.0 }), 1);
    }
    let (n, l) = c.room(0x123);
    assert!(n == 10 && near(l, 0.02, 0.05), "ten cells, whatever the exposure: {n} {l}");
    // From another place of the camera: the same cells.
    let b = Step { eye: [90.0, 50.0, 10.0], ..Step::new(B, 0.02, 0.6, EVENING, 1.0) };
    c.frames(b, 32);
    c.frames(Step::new(A, 0.02, 0.02, EVENING, 1.0), 40);
    let (n, l) = c.room(0x123);
    assert!(n == 20 && near(l, 0.0559, 0.05), "a lamp's view, then the first again: {n} {l}");
    let (lamp, dark) = (c.ray(&b, 3.0).0.expect("a cell"), c.ray(&b, 5.0).0.expect("a cell"));
    assert!(near(lamp, 0.6, 0.05) && near(dark, 0.02, 0.05), "{lamp} {dark}");
    c.frames(Step::new(B, 0.02, 0.02, EVENING, 1.0), 60);
    let off = c.ray(&b, 3.0).0.expect("a cell");
    assert!(off < 0.025, "the lamp put out in view: {off}");
}

/// Cells out of view follow the outside's light, at once after a jump, a little each frame in an evening, and not its
/// measuring from view to view (sky74: the dome's, a sunlit sky looked at east and west); a lamp's cells keep theirs.
/// With the outside's light in the exposed unit of byte 0x1f0 the first gives 16 and the second never moves .
#[test]
fn unseen_cells_follow_the_outside() {
    for bits in [0, DAYCELLS] {
        unseen_cells_follow(bits);
    }
}

fn unseen_cells_follow(bits: u32) {
    let day = 250.0;
    let mut c = Cells::with(bits);
    c.frames(Step::new(A, 80.0, 80.0, NOON, day), 32);
    c.frames(Step::new(B, 80.0, 80.0, NOON, day), 32);
    let a = Step::new(A, 0.0, 0.0, EVENING, 1.0);
    assert!(near(c.ray(&a, 5.0).0.expect("a cell"), 80.0, 0.05));
    c.frames(Step::new(B, 0.02, 0.02, EVENING, 1.0), 120);
    let (cell, room) = c.ray(&a, 5.0);
    assert!(cell.expect("kept") < 0.02 && room.expect("known") < 0.03, "noon to 19:00: {cell:?} {room:?}");
    assert_eq!(c.room(0x123).0, 20, "nothing dropped");

    let mut c = Cells::with(bits);
    c.frames(Step::new(A, 80.0, 80.0, NOON, day), 32);
    let (mut sky, mut last) = (NOON, 80.0f32);
    for _ in 0..240 {
        sky *= 0.98;
        let l = 80.0 * sky / NOON;
        c.frames(Step::new(B, l, l, sky, (day * sky / NOON).max(1.0)), 1);
        let now = c.ray(&a, 5.0).0.expect("a cell");
        assert!((now / l).ln().abs() < 1.25f32.ln(), "an evening: {now} for {l}");
        assert!((now / last).ln().abs() < 0.06, "no jump: {last} to {now}");
        last = now;
    }

    // sky74: the view's rays measure a sunlit sky 1.5 times brighter looking east than west; the dome's light does not
    // move (before sky74 each view's mean was taken, the cell's light with it).
    let mut c = Cells::with(bits);
    let sun = |flags: u32| Step { flags: SUNLIT | flags, ..Step::new(B, 80.0, 80.0, NOON, day) };
    c.frames(sun(0), 8);
    c.frames(sun(WEST), 8);
    c.frames(Step { flags: SUNLIT, ..Step::new(A, 80.0, 80.0, NOON, day) }, 32);
    let was = c.ray(&a, 5.0).0.expect("a cell");
    for k in 0..5 {
        c.frames(sun(if k % 2 == 0 { WEST } else { 0 }), 30);
    }
    let now = c.ray(&a, 5.0).0.expect("a cell");
    assert!(near(now, was, 0.05), "the outside measured otherwise by view: {was} {now}");

    let mut c = Cells::with(bits);
    c.frames(Step::new(A, 0.02, 0.6, EVENING, 1.0), 32);
    c.frames(Step::new(B, 0.02, 0.02, 0.03, 1.0), 90);
    assert!(near(c.ray(&a, 3.0).0.expect("a cell"), 0.6, 0.02), "a lamp at night");
}

/// sky74 (the user, c3nort72play: after a fast turn the light on the walls took a moment to settle): the outside's light a
/// room takes is the sky dome's (roomcells.hlsli rc_dome_step), not the mean of the rays the view happens to cast. Under a
/// sunlit sky (the view's upward rays east 1.5 times brighter than west), once a look about has seen the dome: the
/// room's cells learnt looking out east (A), then the camera at a wall (B) turning west, north, east, south: one frame and
/// 30 frames after each turn an unseen cell, the room's light and the outside's within 5 % of what they were (before
/// sky74 the outside's light went to each view's own mean, 0.2 a frame: 1.5 times between east and west; with sky74's
/// first 8 sectors the bins at the fan's edges moved the whole dome 1.13 times, sky-check's model). The whole sky
/// four times as bright on a far cut: at once, the bins out of view too (every bin seen off one way by over 1 log2); a
/// sixteenth, and back (a time skip, no cut): at once. Twice as bright for a second looking north: no jump, at most 7 % a
/// frame, the bins in view alone (r90: those out of view keep theirs, the outside's light between once and twice; until
/// r90 they took the mean step of those in view and it was twice); twice the outside's light and the cell's once the camera
/// has looked all ways.
#[test]
fn a_room_s_light_does_not_follow_where_the_camera_looks() {
    // dxc 1.10 emits n turns of a longer loop under [unroll(n)] and drops the rest: rc_dome_step's first build took bins
    // 0-7 only, so a camera that never looked south-west never knew the outside's light.
    for e in std::fs::read_dir(set()).expect("the set").flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".hlsl") || name.ends_with(".hlsli") {
            assert!(!std::fs::read_to_string(e.path()).expect("the file").contains("[unroll("), "{name}: [unroll(n)]");
        }
    }
    let day = 250.0;
    let mut c = Cells::new();
    let at = |place: [f32; 2], flags: u32| Step { flags: SUNLIT | flags, ..Step::new(place, 80.0, 80.0, NOON, day) };
    c.frames(at(B, 0), 4);
    c.frames(at(B, WEST), 4);
    c.frames(at(A, 0), 32);
    let a = Step::new(A, 0.0, 0.0, EVENING, 1.0);
    let (cell, room) = c.ray(&a, 5.0);
    let (cell, room) = (cell.expect("a cell"), room.expect("the room's"));
    let sky = c.outside(&a);
    assert!(near(cell, 80.0, 0.05), "{cell}");
    for (k, look) in [WEST, NORTH, 0, SOUTH, WEST, 0].into_iter().enumerate() {
        for frames in [1, 29] {
            c.frames(at(B, look), frames);
            let (now, mean) = c.ray(&a, 5.0);
            let (now, mean) = (now.expect("a cell"), mean.expect("the room's"));
            let out = c.outside(&a);
            assert!(near(now, cell, 0.05) && near(mean, room, 0.05) && near(out, sky, 0.05),
                "turn {k}, {frames} frames on: cell {now} for {cell}, room {mean} for {room}, outside {out} for {sky}");
        }
    }
    c.frames(Step { sky: 4.0 * NOON, hold: 4, far: 4, ..at(B, NORTH) }, 1);
    let out = c.outside(&a);
    assert!(near(out, 4.0 * sky, 0.05), "four times on a far cut: outside {out} for {sky}");
    c.frames(Step { sky: NOON / 16.0, ..at(B, NORTH) }, 1);
    let out = c.outside(&a);
    let now = c.ray(&a, 5.0).0.expect("a cell");
    assert!(near(out, sky / 16.0, 0.05) && near(now, cell / 16.0, 0.05), "a sixteenth: outside {out} for {sky}, cell {now} for {cell}");
    c.frames(at(B, NORTH), 1);
    let mut last = c.outside(&a);
    assert!(near(last, sky, 0.05), "and back: outside {last} for {sky}");
    for k in 0..60 {
        c.frames(Step { sky: 2.0 * NOON, ..at(B, NORTH) }, 1);
        let out = c.outside(&a);
        assert!(out >= 0.995 * last && out <= 1.075 * last, "twice the sky, frame {k}: outside {out} after {last}");
        last = out;
    }
    assert!(last > 1.2 * sky && last < 1.8 * sky, "twice the sky, seen north alone: outside {last} for {sky}");
    for look in [WEST, 0, SOUTH] {
        c.frames(Step { sky: 2.0 * NOON, ..at(B, look) }, 30);
    }
    let (out, now) = (c.outside(&a), c.ray(&a, 5.0).0.expect("a cell"));
    assert!(near(out, 2.0 * sky, 0.05) && near(now, 2.0 * cell, 0.05), "twice the sky, seen all ways: outside {out} for {sky}, cell {now} for {cell}");
}

/// dome76 (the user, c3nort74play: flashbangs indoors, the room washed out white then dark, entering the bedroom most;
/// measured: the outside's light 3.3e3 -> 6.6e4 -> 192 within 15 s, then 7.7 times in 30 s with the camera still, while
/// the title's miss light of 06bb's rays stayed flat: `runlog.py light`'s dome76 line 13 against 0.8-1.4 in c3nort72play).
/// The bins out of view follow what the sky did, not a frame's spread of the bins in view: west learnt, then the camera
/// looks east, where one half of the fan's bins has twice the rays and twice the light and the other half half the
/// light, the halves swapping each frame (rays and light of a bin go together). The outside's light moves at most 7 % a
/// frame and after 400 frames is within 5 % of what it was (sky74 moved the bins out of view by the rays' mean of
/// measured - kept, which the brighter half's rays lead every frame: 161 times in the model).
#[test]
fn the_dome_follows_the_sky_not_the_view_s_spread() {
    let mut c = Cells::new();
    let at = |flags: u32| Step { flags, ..Step::new(A, 80.0, 80.0, NOON, 250.0) };
    let a = Step::new(A, 0.0, 0.0, EVENING, 1.0);
    c.frames(at(WEST), 8);
    c.frames(at(0), 32);
    let was = c.outside(&a);
    assert!(near(was, NOON, 0.03), "{was}");
    let mut last = was;
    for k in 0..400 {
        c.frames(at(TINTED), 1);
        let out = c.outside(&a);
        assert!(out >= last / 1.075 && out <= 1.075 * last, "frame {k}: outside {out} after {last}");
        last = out;
    }
    assert!(near(last, was, 0.05), "a tinted half 400 frames: outside {last} for {was}");
}

/// r90 (r88's switch bit 15 `stilldome`, now the only rule; c3nort89room: the dome's outside 3954 -> 4712 at the table and
/// 2576 -> 10880 in the bathroom with the camera still, while the title's own outdoor light stayed flat): the bins out of
/// view keep their light. An even sky learnt west and east, then looking east the sky 1.5 times as bright for 120 frames
/// (no whole-sky jump: RC_DOME_SKIP is 2 log2): the east fan sees half the dome, so the outside about 1.5^0.5 (1.15-1.3
/// times; with the mean step they took until r90 1.5 times), the west's bins as they were, and the rail (1.5 log2) does
/// nothing (dome_rail_x1024, b48d's word 24, roomcells.hlsli RC_DOME_RAIL_AT, adds 0).
#[test]
fn the_dome_s_bins_out_of_view_keep_their_light() {
    let mut c = Cells::new();
    let at = |sky: f32, flags: u32| Step { flags, ..Step::new(A, 80.0, 80.0, sky, 250.0) };
    let a = Step::new(A, 0.0, 0.0, EVENING, 1.0);
    c.frames(at(NOON, WEST), 8);
    c.frames(at(NOON, 0), 32);
    let was = c.outside(&a);
    assert!(near(was, NOON, 0.03), "{was}");
    let (before, east) = (c.dome(), east_sectors());
    c.frames(at(1.5 * NOON, 0), 120);
    let (out, after) = (c.outside(&a) / was, c.dome());
    assert!(out > 1.15 && out < 1.3, "the outside {out} times");
    for k in (0..128).filter(|k| !east.contains(&(*k as u32 % 32))) {
        assert!((after[k] - before[k]).abs() < 1e-4, "bin {k} out of view: {} for {}", after[k], before[k]);
    }
    assert_eq!(c.dome_rail(), 0, "within the rail");
}

/// r90: a far cut under the same sky moves no bin out of view (until r90 by the mean of measured - kept of the bins seen).
/// An even sky learnt west and east, then the east fan's bins kept 2 times too bright in one half and 2 times too dark in
/// the other, and a far cut looking east: the bins seen take their measure at once, the west's keep theirs.
#[test]
fn a_far_cut_under_the_same_sky_leaves_the_bins_out_of_view() {
    let mut c = Cells::new();
    let at = |flags: u32| Step { flags, ..Step::new(A, 80.0, 80.0, NOON, 250.0) };
    let a = Step::new(A, 0.0, 0.0, EVENING, 1.0);
    c.frames(at(WEST), 8);
    c.frames(at(0), 32);
    let (was, before, east) = (c.outside(&a), c.dome(), east_sectors());
    for k in (0..128u32).filter(|k| east.contains(&(k % 32))) {
        // (Sectors 10-25: 10-19 up, 20-25 down, so the mean of measured - kept is not 0.)
        let wrong = before[k as usize] + if k % 32 < 20 { 1.0 } else { -1.0 };
        c.rig.set_counts(DOME_AT + 80 * (256 + k), &[wrong.to_bits() | 1]);
    }
    c.frames(Step { hold: 4, far: 4, ..at(0) }, 1);
    let (out, after) = (c.outside(&a), c.dome());
    for k in 0..128 {
        let seen = east.contains(&(k as u32 % 32));
        let within = if seen { 0.05 } else { 1e-4 };
        assert!((after[k] - before[k]).abs() < within, "bin {k} (seen {seen}): {} for {}", after[k], before[k]);
    }
    assert!(near(out, was, 0.02), "a cut under the same sky: outside {out} for {was}");
    assert_eq!(c.dome_rail(), 0, "within the rail");
}

/// r90: the rail's limits come from RC_DOME_FEW bins or more. An even sky learnt west and east, then 200 frames in which
/// one bin alone is measured (its 4 rays put straight into its words, no op 3), 2 log2 under the rest: it goes there, the
/// others keep theirs (with limits from that one bin they came down to 1.5 log2 over it: c3nort89room's bathroom moved in
/// jumps of 0.04-0.08 log2 with its few bins), and the outside's light falls by its 128th alone.
#[test]
fn one_bin_in_view_sets_no_limits_for_the_rest() {
    let mut c = Cells::new();
    let at = |flags: u32| Step { flags, ..Step::new(A, 80.0, 80.0, NOON, 250.0) };
    let a = Step::new(A, 0.0, 0.0, EVENING, 1.0);
    c.frames(at(WEST), 8);
    c.frames(at(0), 32);
    let (was, before) = (c.outside(&a), c.dome());
    let one = 12usize;
    let sum = (4.0 * 32.0 * (before[one] - 2.0)) as u32;
    for _ in 0..200 {
        c.n += 1;
        c.rig.set_tail(c.n, 0, 0, at(0).eye);
        c.rig.set_counts(DOME_AT + 80 * one as u32, &[sum]);
        c.rig.set_counts(DOME_AT + 80 * (128 + one as u32), &[4]);
        c.op(1, &at(0), 32);
    }
    let (out, after) = (c.outside(&a) / was, c.dome());
    for k in 0..128 {
        let want = before[k] - if k == one { 2.0 } else { 0.0 };
        let within = if k == one { 0.02 } else { 1e-4 };
        assert!((after[k] - want).abs() < within, "bin {k}: {} for {want}", after[k]);
    }
    assert!(near(out, 2.0f32.powf(-2.0 / 128.0), 0.002), "the outside {out} times");
    assert_eq!(c.dome_rail(), 0, "one bin: no rail");
}

/// dome-check76: how far the bins out of view stand from those in view is bounded (roomcells.hlsli RC_DOME_RAIL): no
/// measure pulls them back while they stay out of view. An even sky learnt west
/// and east, then the west half's bins (sectors 26-31 and 0-9: the fan's ways as roomcells_test.hlsl casts them) set 16
/// times too bright: looking east they come back 0.1 log2 a frame, the outside's light never rising, until they stand
/// 1.5 log2 over the bins in view, the outside's light 2^0.75 times what it was (dome76 kept them: 4 times). r90:
/// dome_rail_x1024 adds what it moved them by, half the dome's bins 2.5 log2: 1280.
#[test]
fn bins_out_of_view_stay_within_the_sky_s_range() {
    let mut c = Cells::new();
    let at = |flags: u32| Step { flags, ..Step::new(A, 80.0, 80.0, NOON, 250.0) };
    let a = Step::new(A, 0.0, 0.0, EVENING, 1.0);
    c.frames(at(WEST), 8);
    c.frames(at(0), 32);
    let was = c.outside(&a);
    assert!(near(was, NOON, 0.03), "{was}");
    let east = east_sectors();
    // A dome bin's kept light: RC_DAY_AT + 12 + 80 x (2 x 128 + bin), log2 + 20, its lowest bit clear (not measured).
    let bright = (NOON.log2() + 24.0).to_bits() & !1;
    let mut away = 0;
    for sector in (0..32u32).filter(|s| !east.contains(s)) {
        for ring in 0..4u32 {
            c.rig.set_counts(DOME_AT + 80 * (256 + 32 * ring + sector), &[bright]);
            away += 1;
        }
    }
    assert_eq!(away, 64, "the east fan sees half the dome");
    c.frames(at(0), 1);
    let mut last = c.outside(&a);
    assert!(last > 3.5 * was, "the west half 16 times, back 0.1: {last} for {was}");
    for k in 0..40 {
        c.frames(at(0), 1);
        let out = c.outside(&a);
        assert!(out <= 1.0001 * last && out >= last / 1.075, "frame {k}: outside {out} after {last}");
        last = out;
    }
    assert!(near(last, was * 2.0f32.powf(0.75), 0.04), "the west half 1.5 over the east: outside {last} for {was}");
    let pulled = c.dome_rail();
    assert!((1200..=1330).contains(&pulled), "dome_rail_x1024 {pulled}");
}

/// The count of cells that come back as they were kept tells a light that held from one that changed.
#[test]
fn cells_seen_again_are_checked() {
    for bits in [0, DAYCELLS] {
        cells_seen_again(bits);
    }
}

fn cells_seen_again(bits: u32) {
    let mut c = Cells::with(bits);
    c.frames(Step::new(A, 0.02, 0.6, EVENING, 1.0), 32);
    c.frames(Step::new(B, 0.02, 0.02, EVENING, 1.0), 160);
    c.frames(Step::new(A, 0.02, 0.6, EVENING, 1.0), 40);
    assert_eq!((c.sum(11), c.sum(12)), (10, 10));
    c.frames(Step::new(B, 0.02, 0.02, EVENING, 1.0), 160);
    c.frames(Step::new(A, 0.06, 1.8, EVENING, 1.0), 40);
    assert_eq!((c.sum(11), c.sum(12)), (20, 10), "three times as bright: none the same");
}

/// A full table empties with the camera outside, and the next room has its cells at once; from outside the room seen puts
/// its own (room72), once there is a place.
#[test]
fn a_full_table_gives_way() {
    let mut c = Cells::new();
    c.frames(Step::new(A, 0.02, 0.02, EVENING, 1.0), 5);
    for room in [0x141, 0x142, 0x143, 0x144] {
        c.frames(Step { room, at: [0.5, 0.5], cells: 32, rows: 32, ..Step::new(A, 0.02, 0.02, EVENING, 1.0) }, 3);
    }
    let made = c.sum(4);
    assert!(made > 3700 && c.sum(3) > 0, "full: {made}");
    let street = Step { room: 0x145, at: [0.5, 0.5], cells: 32, flags: 256, ..Step::new(A, 0.02, 0.02, EVENING, 1.0) };
    c.frames(street, 360);
    assert_eq!(c.sum(4), made + 32, "the street makes its room's 32, no more");
    assert!(c.sum(10) >= 900, "given back: {}", c.sum(10));
    let dropped = c.sum(3);
    c.frames(Step { room: 0x2c1, ..Step::new(A, 0.02, 0.02, EVENING, 1.0) }, 30);
    assert_eq!((c.room(0x2c1).0, c.sum(3)), (10, dropped));
    // A house of 2400 cells has a place for all but 1 % of them.
    let mut c = Cells::new();
    c.frames(Step::new(A, 0.02, 0.02, EVENING, 1.0), 1);
    for room in [0x141, 0x142, 0x143] {
        c.frames(Step { room, at: [0.5, 0.5], cells: 32, rows: 25, ..Step::new(A, 0.02, 0.02, EVENING, 1.0) }, 1);
    }
    assert!(c.sum(4) > 0 && c.sum(3) <= 24, "{} of 2400 without a place", c.sum(3));
}

/// A ray does not take the light of the floor it runs along, and takes that of a wall it goes against. Without the sides
/// the floor gives its 0.3 too .
#[test]
fn a_ray_takes_what_faces_it() {
    let mut c = Cells::new();
    let floor = Step { flags: FLOOR, ..Step::new(A, 0.3, 0.3, EVENING, 1.0) };
    let wall = Step::new(B, 0.3, 0.3, EVENING, 1.0);
    c.frames(floor, 12);
    c.frames(wall, 12);
    assert_eq!(c.room(0x123).0, 20);
    assert_eq!(c.ray(&floor, 5.0).0, None, "along the floor");
    assert!(near(c.ray(&wall, 5.0).0.expect("a cell"), 0.3, 0.05), "against the wall");
}

impl Cells {
    /// room72: the scene of [`a_room_seen_from_outside_takes_the_light_it_takes_inside`] as the camera sees it: from the
    /// street (its window texel-aligned, 2 x 1.25 m: the front 10 m off at depth 0.1, lit 30, no room; through the window
    /// the back wall at 14 m, 0.3, a room's), or from inside (the west wall 6 m off, 0.3, a room's). t245 is the null view.
    fn scene(&mut self, street: bool) {
        let window = |x: u32, y: u32, n: f32| [x, y].iter().all(|&k| (10.0 * (2.0 * (k as f32 + 0.5) / n - 1.0)).abs() < 0.625);
        let depth = move |x, y| [if !street { 1.0 / 6.0 } else if window(x, y, 64.0) { 1.0 / 14.0 } else { 0.1 }, 0.0, 0.0, 0.0];
        let lit = move |x, y| [if street && !window(x, y, 32.0) { 30.0 } else { 0.3 }; 4];
        let room = move |x, y| [if street && !window(x, y, 64.0) { 0.0 } else { 1.0 }, 0.0, 0.0, 0.0];
        self.rig.texture_in(DEPTH, [64, 64], false, depth);
        self.rig.texture_in(INPUTS_AT, [32, 32], false, lit);
        self.rig.texture_in(INPUTS_AT + 1, [64, 64], false, room);
        self.rig.texture_none(INPUTS_AT + 2);
    }

    /// op 6: the march's hit, the hit on a face the pixel lies behind, on a room's surface, the light the ray takes (None:
    /// none) and the march's own light at its hit.
    fn march(&mut self, s: &Step) -> (bool, bool, bool, Option<f32>, f32) {
        self.rig.set_tail(self.n + 1, 0, 0, s.eye);
        self.op(6, s, 1);
        let w = |k: usize| word(self.rig.out.1, k);
        let l = f32::from_bits(w(3));
        (w(0) == 1, w(1) == 1, w(2) == 1, (l >= 0.0).then_some(l), f32::from_bits(w(4)))
    }
}

/// room72 (roomcells.hlsli `rc_hit`, `rc_learns`): a room's pixel seen through its window from the street takes the
/// light the same ray takes from inside. The street's camera at (100, 40, 10) looks north at the house's front (y 50, lit
/// 30); the pixel at (100, 50.15, 10.5), 0.15 m behind the front's face, shows through the window. Its ray west along the
/// inside of the front meets that sunlit face in the march (0.17 m behind it): before room72 it took 30, 100 times the
/// 0.3 the ray takes from inside, where the camera at (102, 50.5, 10) looks west and the march meets the room's west wall
/// (x 96, facing east, 0.3). A hit on a face the pixel lies behind is none, and the wall's cell stands in: within 10 % of
/// the inside's. The cells learn from the street: a room's pixels put, a portal's do not. b48d takes the view's mean of
/// the room from hits on a room's surface only, and asks `rc_learns` where it asked `rc_ours`.
#[test]
fn a_room_seen_from_outside_takes_the_light_it_takes_inside() {
    let b48d = std::fs::read_to_string(set().join("b48d48f8304e5bd3.compute.hlsl")).expect("the file");
    assert_eq!(b48d.matches("bool gi_put = gi_room && gi_hit.hit && rc_met.room && !gi_through;").count(), 1);
    // r86 review: a ray switch bit 11 took off the day is still through its opening (not in the mean).
    assert_eq!(b48d.matches("bool gi_through = (nort_out || nort_day_off) && nort_day.inside && ").count(), 1);
    assert_eq!(b48d.matches("rc_learns(rc_inside, rc_cam, _875, !rc_inside && nort_rooms(_160, _607).portal)").count(), 1);
    assert_eq!(b48d.matches("rc_ours(").count(), 0, "the cells' gate is rc_learns");
    let street = Step { eye: [100.0, 40.0, 10.0], ..Step::new([100.0, 50.15], -1.0, 0.03, 0.5, 1.0) };
    let inside = Step { eye: [102.0, 50.5, 10.0], flags: 4096, ..street };
    let wall = Step { cells: 1, ..Step::new([96.5, 50.5], 0.3, 0.3, EVENING, 1.0) };
    for learnt_outside in [false, true] {
        let mut c = Cells::new();
        if learnt_outside {
            c.frames(Step { flags: 256 | 8192, ..wall }, 32);
            assert_eq!(c.sum(4), 0, "an instance with a portal seen from the street puts nothing");
            c.frames(Step { flags: 256, ..wall }, 32);
            assert_eq!(c.sum(4), 1, "a room's pixel seen from the street puts into its cell");
        } else {
            c.frames(wall, 32);
        }
        c.scene(false);
        let (hit, behind, room, from_inside, _) = c.march(&inside);
        assert!(hit && !behind && room, "inside: the west wall on the screen ({hit} {behind} {room})");
        let from_inside = from_inside.expect("a light");
        assert!(near(from_inside, 0.3, 0.01), "inside: {from_inside}");
        c.scene(true);
        let (hit, behind, room, from_street, met) = c.march(&street);
        assert!(hit && near(met, 30.0, 0.01), "the street: the march meets the front's sunlit face ({hit} {met})");
        assert!(behind && !room, "the street: a face the pixel lies behind, no room's ({behind} {room})");
        let from_street = from_street.expect("the wall's cell");
        assert!(near(from_street, from_inside, 0.1), "learnt outside {learnt_outside}: {from_street} for {from_inside}");
    }
}

/// A room lit by lamps alone keeps its light from noon to 19:00 (0 with all of a noon's light put down to the day), and a
/// lamp put out at noon goes out of a cell in view (1.6 for 1.0 where the lamps' part gives nothing for the day's).
#[test]
fn lamps_by_day_are_told_from_daylight() {
    for bits in [0, DAYCELLS] {
        lamps_by_day(bits);
    }
}

fn lamps_by_day(bits: u32) {
    let mut c = Cells::with(bits);
    let a = Step::new(A, 0.1, 0.3, NOON, 250.0);
    c.frames(a, 32);
    c.frames(Step::new(B, 0.1, 0.1, EVENING, 1.0), 120);
    let kept = c.ray(&a, 5.0).0.expect("a cell");
    assert!((0.08..0.12).contains(&kept), "learnt at noon, unseen at 19:00: {kept}");

    let mut c = Cells::with(bits);
    c.frames(Step::new(A, 3.0, 3.0, EVENING, 1.0), 32);
    c.frames(Step::new(B, 1.0, 1.0, NOON, 250.0), 60);
    c.frames(Step::new(A, 1.0, 1.0, NOON, 250.0), 60);
    let out = c.ray(&a, 5.0).0.expect("a cell");
    assert!(out < 1.05, "a lamp put out by day: {out}");
}

/// Cells in mid-air, where a person stood, go once the camera has seen through them for 24 frames; cells with something
/// before them, cells that give light and cells during a hold stay.
#[test]
fn cells_seen_through_are_given_back() {
    for bits in [0, DAYCELLS] {
        cells_seen_through(bits);
    }
}

fn cells_seen_through(bits: u32) {
    let mut c = Cells::with(bits);
    let lit = Step { flags: SEES, eye: [105.0, 42.0, 10.0], ..Step::new(A, 0.02, 0.02, EVENING, 1.0) };
    let empty = Step { cells: 0, ..lit };
    c.depth(5.0);
    c.frames(lit, 40);
    c.frames(empty, 40);
    assert_eq!(c.room(0x123).0, 10, "something stands before them");
    c.depth(20.0);
    c.frames(lit, 40);
    assert_eq!(c.room(0x123).0, 10, "they give light");
    c.frames(Step { hold: 1, ..empty }, 30);
    assert_eq!((c.room(0x123).0, c.sum(9)), (10, 0), "held");
    c.frames(empty, 30);
    assert_eq!((c.room(0x123).0, c.sum(9), c.sum(10)), (0, 10, 10), "seen through");
}

/// r94 (switch bit 7, `daycells`; roomcells.hlsli RC_LIT_BY_DAY, `rc_fill_light`): a cell that got light at night alone
/// keeps no part of the day, so at noon it gave what it gave at night (c3nortpf4). With the bit it gives the room's light by
/// day, or the view's mean where too few cells are known, until it got light by day once; then its own again, at once, and
/// the next noon too. Rooms A (y 50) and B (y 54) are ten cells each of one room; a ray meets one of A's.
#[test]
fn a_cell_never_lit_by_day_gives_the_room_s_light_by_day() {
    let day = 250.0;
    let night = Step::new(A, 0.02, 0.02, EVENING, 1.0);
    let noon = |at: [f32; 2], light: f32| Step::new(at, light, light, NOON, day);
    for bits in [0, DAYCELLS] {
        let on = bits != 0;
        let mut c = Cells::with(bits);
        c.frames(night, 32);
        assert!(near(c.fill(&night, 5.0).0, 0.02, 0.05) && !c.fill(&night, 5.0).1, "at night its own");
        // Noon, B in view (past the frames nothing is put after the jump): A was never seen by day.
        c.frames(noon(B, 80.0), 120);
        let (l, unlearnt) = c.fill(&noon(A, 1.0), 5.0);
        let cells = c.room(0x123).0;
        if on {
            assert!(near(l, 80.0, 0.1) && unlearnt && cells == 10, "the room's light: {l} {unlearnt}, {cells} cells");
        } else {
            assert!(l < 1.0 && !unlearnt && cells == 20, "a night's light: {l} {unlearnt}, {cells} cells");
        }
        // A in view for one frame: its own light, whole with the bit, and it counts in the room's again.
        c.frames(noon(A, 40.0), 1);
        c.frames(noon(B, 80.0), 1);
        let (l, unlearnt) = c.fill(&noon(A, 1.0), 5.0);
        assert!(!unlearnt && c.room(0x123).0 == 20, "known: {unlearnt}");
        assert!(!on || near(l, 40.0, 0.05), "its own light after one frame: {l}");
    }
    // Noon, evening, noon: A, unseen since the first, keeps its own light at the second.
    let mut c = Cells::with(DAYCELLS);
    c.frames(noon(A, 40.0), 32);
    c.frames(Step::new(B, 0.02, 0.02, EVENING, 1.0), 120);
    c.frames(noon(B, 80.0), 120);
    let (l, unlearnt) = c.fill(&noon(A, 1.0), 5.0);
    assert!(near(l, 40.0, 0.05) && !unlearnt, "the second noon: {l} {unlearnt}");
    // Twilight: light got at an outside of 20 is no day's (rc_day_share is 0.87 there).
    let mut c = Cells::with(DAYCELLS);
    c.frames(Step::new(A, 0.2, 0.2, 20.0, 1.0), 32);
    c.frames(noon(B, 80.0), 120);
    let (l, unlearnt) = c.fill(&noon(A, 1.0), 5.0);
    assert!(near(l, 80.0, 0.1) && unlearnt, "learnt in twilight: {l} {unlearnt}");
    // A time skip with A in view, the camera turned to B within RC_QUIET: the first frame that knows the noon takes the light
    // put the frame before, still a night's, which is no day's.
    let mut c = Cells::with(DAYCELLS);
    c.frames(night, 32);
    c.frames(noon(A, 0.02), 3);
    c.frames(noon(B, 80.0), 120);
    let (l, unlearnt) = c.fill(&noon(A, 1.0), 5.0);
    let cells = c.room(0x123).0;
    assert!(near(l, 80.0, 0.1) && unlearnt && cells == 10, "in view as the night became noon: {l} {unlearnt}, {cells} cells");
    // Four known cells: the room has no light of its own, so the mean of the view's own rays (33); where that is 0 the
    // cell's own.
    let mut c = Cells::with(DAYCELLS);
    c.frames(night, 32);
    c.frames(Step { cells: 4, ..noon(B, 80.0) }, 120);
    assert_eq!(c.ray(&noon(A, 1.0), 5.0).1, None, "four cells are no room's light");
    let (l, unlearnt) = c.fill(&noon(A, 33.0), 5.0);
    assert!(near(l, 33.0, 0.01) && unlearnt, "the view's mean: {l} {unlearnt}");
    let l = c.fill(&noon(A, 0.0), 5.0).0;
    assert!(near(l, 0.02, 0.05), "no light known: the cell's own: {l}");
}

/// r94: from an outside of 200 to 1200 in steps of 2 % (a morning; 5 frames each: the room's mean takes a tenth of a change
/// of up to 2 % a frame, so one of 2 % every frame runs ahead of it and is caught up with at once, whatever the bit) a cell
/// learnt at night gives way to the room's light smoothly: in no frame does the light a ray takes move by over a tenth of
/// the room's, nor the room's by over a tenth of it.
#[test]
fn a_morning_takes_the_night_s_cells_over_smoothly() {
    let mut c = Cells::with(DAYCELLS);
    c.frames(Step::new(A, 0.02, 0.02, EVENING, 1.0), 32);
    let at = |sky: f32| Step::new(B, 80.0 * sky / NOON, 80.0 * sky / NOON, sky, day_of(sky));
    let mut sky = 200.0;
    c.frames(at(sky), 120);
    let ray = |c: &mut Cells, sky: f32| {
        let a = Step { at: A, ..at(sky) };
        let l = c.fill(&a, 5.0).0;
        (l, c.ray(&a, 5.0).1.expect("the room's light"))
    };
    let (mut last, mut room) = ray(&mut c, sky);
    assert!(last < 0.03, "before 300 its own: {last}");
    while sky < 1200.0 {
        sky *= 1.02;
        for frame in 0..5 {
            c.frames(at(sky), 1);
            let (l, m) = ray(&mut c, sky);
            assert!((l - last).abs() <= 0.1 * m, "outside {sky}, frame {frame}: {last} to {l}, the room's {m}");
            assert!((m / room - 1.0).abs() <= 0.1, "outside {sky}, frame {frame}: the room's {room} to {m}");
            (last, room) = (l, m);
        }
    }
    c.frames(at(sky), 60);
    let (l, m) = ray(&mut c, sky);
    assert!(near(l, m, 0.02) && near(m, 80.0 * sky / NOON, 0.05), "by day the room's: {l} {m}");
}

/// The exposure's word 0 for a picture under the outside's light `sky`, as [`unseen_cells_follow_the_outside`] has it.
fn day_of(sky: f32) -> f32 {
    (250.0 * sky / NOON).max(1.0)
}

/// r94: the mark of a cell lit by day stays through the count of the frames it is seen through, whose word it shares: after
/// 23 of them A gives its own light at noon (40; the room's is the mean of A's and B's), and the 24th gives it back.
#[test]
fn a_cell_seen_through_keeps_its_day_s_mark() {
    let mut c = Cells::with(DAYCELLS);
    let eye = [105.0, 42.0, 10.0];
    let lit = |at: [f32; 2], light: f32| Step { flags: SEES, eye, ..Step::new(at, light, light, NOON, 250.0) };
    let empty = Step { cells: 0, ..lit(A, 40.0) };
    c.depth(5.0);
    c.frames(lit(B, 80.0), 40);
    c.frames(lit(A, 40.0), 40);
    c.depth(20.0);
    // (The first of these frames takes the last one's light.)
    c.frames(empty, 24);
    assert_eq!((c.room(0x123).0, c.sum(9)), (20, 0), "seen through 23 frames");
    let (l, unlearnt) = c.fill(&empty, 5.0);
    assert!(near(l, 40.0, 0.05) && !unlearnt, "its own light: {l} {unlearnt}");
    c.frames(empty, 1);
    assert_eq!((c.room(0x123).0, c.sum(9)), (10, 10), "the 24th frame");
}

/// Rooms whose numbers end alike share a slot by turns; a cut's four frames put nothing; a whole dispatch on ten places
/// adds up (64 groups: no sample lost, none on another place).
#[test]
fn rooms_take_turns_and_cuts_are_held() {
    let mut c = Cells::new();
    c.frames(Step::new(A, 0.02, 0.02, EVENING, 1.0), 12);
    c.frames(Step { room: 0x143, ..Step::new(A, 0.3, 0.3, EVENING, 1.0) }, 12);
    let (n, l) = c.room(0x143);
    assert!(n == 10 && near(l, 0.3, 0.05) && c.room(0x123).0 == 0);
    c.frames(Step::new(A, 0.02, 0.02, EVENING, 1.0), 4);
    let (n, l) = c.room(0x123);
    assert!(n == 10 && near(l, 0.02, 0.05), "{n} {l}");
    let (held, samples) = (c.sum(1), c.sum(0));
    for hold in [4, 3, 2, 1, 0] {
        c.frames(Step { hold, ..Step::new(B, 5.0, 5.0, EVENING, 1.0) }, 1);
    }
    assert_eq!((c.sum(1) - held, c.sum(0) - samples), (40, 50));
}

/// b48d's hold word (roomcells.hlsli RC_HOLD_AT) that 34fb's seed reads (ghost58): bit 0 while the cells hold, bit 1
/// only while that is a camera's far jump (openings.rs FAR) or the outside's light is not known yet; a jump of the outside's light (over
/// e^0.7) holds the cells and not the seed. Read through the test pass's ray op (word 6), after the frames' takes.
#[test]
fn the_hold_word_tells_a_camera_s_jump_from_the_outside_s() {
    let mut c = Cells::new();
    let hold = |c: &mut Cells| {
        c.ray(&Step::new(A, 80.0, 80.0, NOON, 250.0), 0.0);
        word(c.rig.out.1, 6)
    };
    c.frames(Step::new(A, 80.0, 80.0, NOON, 250.0), 1);
    assert_eq!(hold(&mut c), 3, "the outside's light not known yet");
    c.frames(Step::new(A, 80.0, 80.0, NOON, 250.0), 8);
    assert_eq!(hold(&mut c), 0, "a still noon");
    c.frames(Step { hold: 4, far: 4, ..Step::new(A, 80.0, 80.0, NOON, 250.0) }, 1);
    assert_eq!(hold(&mut c), 3, "a camera's far jump");
    c.frames(Step::new(A, 80.0, 80.0, NOON, 250.0), 1);
    assert_eq!(hold(&mut c), 0, "walking on");
    c.frames(Step { hold: 4, ..Step::new(A, 80.0, 80.0, NOON, 250.0) }, 1);
    assert_eq!(hold(&mut c), 1, "a quick turn about him: the cells hold, the seed does not (ghost59)");
    c.frames(Step::new(A, 80.0, 80.0, NOON, 250.0), 1);
    assert_eq!(hold(&mut c), 0, "walking on");
    c.frames(Step::new(A, 80.0, 80.0, NOON * 8.0, 250.0), 2); // over RC_DOME_SKIP (2 log2): the dome moves at once (dome76)
    assert_eq!(hold(&mut c), 1, "the outside's light jumped: the cells hold, the seed does not");
}

// ---- The day rays' light kept by opening place and way out (roomcells.hlsli `rc_day_*`, ghost59 D2), by the same
// program: op 4 for b48d's day rays (lanes 0-15 along one way, 16-31 along the next), op 5 for what a day ray takes.

/// What a day ray takes from a bin: its kept light (before the store scale) once settled, the bin's updates, its tag,
/// and its two banks' counts.
type Kept = (Option<f32>, u32, u32, [u32; 2]);

impl Cells {
    fn day_op(&mut self, op: u32, s: &Step, place: u32, bin: u32, tag: u32, groups: u32) {
        let user = [op | s.flags | self.bits, place | bin << 8 | tag << 16, 0, 0, (s.light / s.decode).to_bits(), 0, s.decode.to_bits(), s.sky.to_bits()];
        let pso = self.pso.clone();
        self.rig.run(&pso, user, [groups, 1, 1], 1);
    }

    /// Frames of day rays: the outside's light, the first 32 groups' takes, then `groups` groups of day rays of `s.light`.
    fn day_frames(&mut self, s: Step, place: u32, bin: u32, groups: u32, times: u32) {
        for _ in 0..times {
            self.n += 1;
            self.rig.set_tail(self.n, s.hold, s.far, s.eye);
            self.op(3, &s, 16);
            self.op(1, &s, 32);
            self.day_op(4, &s, place, bin, 0, groups);
        }
    }

    /// What a day ray of opening `tag` takes from a bin in the next frame.
    fn kept(&mut self, s: &Step, place: u32, bin: u32, tag: u32) -> Kept {
        self.rig.set_tail(self.n + 1, 0, 0, s.eye);
        self.day_op(5, s, place, bin, tag, 1);
        let w = |k: usize| word(self.rig.out.1, k);
        ((w(0) == 1).then(|| f32::from_bits(w(1))), w(2), w(3), [w(4), w(5)])
    }
}

/// A bin takes a frame's day rays whole at first, then steps (at least 0.1); a day ray takes its own light until its bin
/// was updated twice, then the bin's, by the outside's light of its frame; the banks take turns; a quick turn keeps
/// it; a far cut, another opening in the place or none begin it again; a bin is the ray's opening's only (its tag), and
/// one place's rays stay out of another's.
#[test]
fn a_day_ray_takes_its_opening_s_kept_light() {
    let mut c = Cells::new();
    let window = |place: u32, tag: u32| Opening {
        corner: [3.0, -1.0, -0.5],
        edges: [[0.0, 2.0, 0.0], [0.0, 0.0, 1.0]],
        room: 0x123,
        place,
        tag,
    };
    c.rig.set_openings(&[window(6, 8), window(5, 3)]);
    let at = |light: f32| Step::new(A, light, 0.0, NOON, 250.0);
    // Frame 1 learns the outside's light and puts nothing (held); frame 2's rays, 64 a way, wait in its bank (0).
    c.day_frames(at(6.0), 5, 9, 4, 2);
    assert_eq!(c.kept(&at(6.0), 5, 9, 3), (None, 0, 3, [64, 0]), "a bank filled, none taken yet");
    assert_eq!(c.kept(&at(6.0), 5, 10, 3), (None, 0, 3, [64, 0]), "the wave's other way, in its own bin");
    c.day_frames(at(6.0), 5, 9, 4, 1);
    assert_eq!(c.kept(&at(6.0), 5, 9, 3), (None, 1, 3, [0, 64]), "taken once: the ray keeps its own; the banks turn");
    c.day_frames(at(6.0), 5, 9, 4, 1);
    let (kept, updates, _, banks) = c.kept(&at(6.0), 5, 9, 3);
    assert!(updates == 2 && banks == [64, 0] && near(kept.expect("settled"), 6.0, 0.003), "{kept:?} {updates} {banks:?}");
    assert_eq!(c.kept(&at(6.0), 5, 9, 4), (None, 2, 3, [64, 0]), "another opening's ray");
    assert_eq!(c.kept(&at(6.0), 6, 9, 8), (None, 0, 8, [0, 0]), "the other place: nothing of this one's");

    // The light halves: the first frame's take is of the last 6.0 rays, the next goes a quarter of the way (the bin's
    // fourth update), then on to it.
    c.day_frames(at(3.0), 5, 9, 4, 2);
    let first = c.kept(&at(3.0), 5, 9, 3).0.expect("kept");
    assert!(near(first, 5.25, 0.005), "{first}");
    let mut last = first;
    for _ in 0..30 {
        c.day_frames(at(3.0), 5, 9, 4, 1);
        let now = c.kept(&at(3.0), 5, 9, 3).0.expect("kept");
        assert!(now <= last + 1e-4 && now >= 3.0 - 1e-3, "{now} after {last}");
        last = now;
    }
    assert!(near(last, 3.0, 0.05), "{last}");

    // The outside's light of the frame, twice what it was: twice the light, at once. (What it was is the dome's, within
    // its bins' 1/32 of log2 of NOON: sky74.)
    let sky = 0x1180 + 8 + 8 * ((c.n + 1) & 1);
    let was = c.outside(&at(3.0));
    assert!(near(was, NOON, 0.03), "{was}");
    c.rig.set_counts(sky, &[(2.0 * was).to_bits()]);
    let twice = c.kept(&at(3.0), 5, 9, 3).0.expect("kept");
    assert!(near(twice, 2.0 * last, 0.002), "{twice} for {last}");
    c.rig.set_counts(sky, &[was.to_bits()]);

    // A quick turn about him holds the bins' rays and keeps what they hold; a far cut begins them again.
    c.day_frames(Step { hold: 4, ..at(3.0) }, 5, 9, 4, 1);
    assert!(near(c.kept(&at(3.0), 5, 9, 3).0.expect("kept"), last, 0.01));
    c.day_frames(Step { hold: 4, far: 4, ..at(3.0) }, 5, 9, 4, 1);
    assert_eq!(c.kept(&at(3.0), 5, 9, 3), (None, 0, 3, [0, 0]), "a far cut");
    c.day_frames(at(1.5), 5, 9, 4, 2);
    assert_eq!(c.kept(&at(1.5), 5, 9, 3).0, None, "taken once since");
    c.day_frames(at(1.5), 5, 9, 4, 1);
    assert!(near(c.kept(&at(1.5), 5, 9, 3).0.expect("kept"), 1.5, 0.003), "the new place's light alone");

    // Another opening takes the place: nothing carries over, and the old one's rays take nothing.
    c.rig.set_openings(&[window(6, 8), window(5, 4)]);
    c.day_frames(at(9.0), 5, 9, 4, 1);
    let filled = if c.n & 1 == 0 { [64, 0] } else { [0, 64] };
    assert_eq!(c.kept(&at(9.0), 5, 9, 4), (None, 0, 4, filled), "the frame's rays in its bank alone");
    c.day_frames(at(9.0), 5, 9, 4, 2);
    assert!(near(c.kept(&at(9.0), 5, 9, 4).0.expect("kept"), 9.0, 0.003));
    assert_eq!(c.kept(&at(9.0), 5, 9, 3).0, None, "the opening before");
    // No opening there: begun again.
    c.rig.set_openings(&[window(6, 8)]);
    c.day_frames(at(9.0), 5, 9, 4, 1);
    assert_eq!(c.kept(&at(9.0), 5, 9, 4).1, 0);
    assert_eq!(c.kept(&at(9.0), 5, 9, 0).0, None, "no tag of 0 is taken");
}

/// r95, roomcells_test.hlsl: the switch's bits 12 (with 11) and 10, every op: whose light the day bins hold and who takes it,
/// by the real latch; op 8 by r94's steps in place of `rc_day_ray` ([`BEFORE`]).
const SEENDAY: u32 = 1 << 22;
const PLACEDGATE: u32 = 1 << 23;
const BEFORE: u32 = 1 << 24;
/// The camera at the world's middle looks west, away from the window (else east, at it).
const AWAY: u32 = WEST;
/// A bin's tag with the picture's light in it (roomcells.hlsli RC_DAY_OWN).
const OWN: u32 = 0x8000_0000;

/// A ray of b48d at `o` (x, y; z 0.2, of the camera's) out along the angle `way` from +x, as op 8 gives it.
#[derive(Clone, Copy)]
struct Ray {
    room: u32,
    o: [f32; 2],
    way: f32,
    /// The title's lookup (stored units).
    title: f32,
    /// Bits 13 day, 14 looked up beyond, 15 by the second try, 16 taken off the day, 17 the probe's flag, 18-24 the ray's
    /// number, 25 the march ended in the sky.
    word: u32,
    /// What the march met, metres along the ray (0: nothing).
    met: f32,
}

const DAY: u32 = 7 << 13;
const FIRST_TRY: u32 = 3 << 13;
const OFF: u32 = 1 << 16;
const FLAGGED: u32 = 1 << 17;

/// What it takes: its light, the bin's, the picture's; and as a thin ray: whether, and that light.
type Took = (f32, bool, bool, Option<f32>);

impl Cells {
    /// The room 0x123 and one of another house (0x2c1), each with a window 3 m east (2 x 1 m, its outside beyond it), and the
    /// picture: 16 x 16, sky everywhere, `lit` as the picture holds it.
    fn seen_scene(&mut self, lit: f32) {
        let window = |room: u32, place: u32, tag: u32| Opening {
            corner: [3.0, -1.0, -0.3],
            edges: [[0.0, 2.0, 0.0], [0.0, 0.0, 1.0]],
            room,
            place,
            tag,
        };
        self.rig.set_openings(&[window(0x123, 5, 3), window(0x2c1, 6, 8)]);
        self.rig.texture_in(DEPTH, [16, 16], false, |_, _| [0.0; 4]);
        self.rig.texture_in(INPUTS_AT, [8, 8], false, move |_, _| [lit; 4]);
        self.rig.texture_none(INPUTS_AT + 2);
    }

    /// b957's word of this frame (roomcells.hlsli NORT_DAYGATE_ACC_AT): it ran and met lights of `l0` (none: 0).
    fn lights(&mut self, l0: f32) {
        self.rig.set_counts(0x119c, &[0x8000_0000 | l0.to_bits()]);
    }

    /// The latch's word (roomcells.hlsli NORT_DAYGATE_AT; past COUNTS_BYTES, all that [`Rig::counts`] reads).
    fn gate(&mut self) -> u32 {
        // SAFETY: an open list, live buffers: 4 bytes of the state's STATE_BYTES, the first 4 of the copy's COUNTS_BYTES.
        unsafe { self.rig.card.list.CopyBufferRegion(&self.rig.back.0, 0, &self.rig.counts, 0x1198, 4) };
        self.rig.card.run();
        word(self.rig.back.1, 0)
    }

    /// The latch, as b48d's first lane takes b957's word.
    fn latch(&mut self, s: &Step) {
        self.day_op(7, s, 0, 0, 0, 1);
    }

    fn ray_op(&mut self, s: &Step, r: &Ray) -> Took {
        let user = [8 | s.flags | self.bits, r.room | r.word, r.o[0].to_bits(), r.o[1].to_bits(), r.title.to_bits(), r.way.to_bits(),
            s.decode.to_bits(), r.met.to_bits()];
        let pso = self.pso.clone();
        self.rig.run(&pso, user, [1, 1, 1], 1);
        let w = |k: usize| word(self.rig.out.1, k);
        (f32::from_bits(w(0)), w(1) == 1, w(2) == 1, (w(3) == 1).then(|| f32::from_bits(w(4))))
    }

    /// `times` frames with a wave of `r`; what the last one's rays took.
    fn ray_frames(&mut self, s: Step, r: Ray, times: u32) -> Took {
        let mut took = (0.0, false, false, None);
        for _ in 0..times {
            self.n += 1;
            self.rig.set_tail(self.n, s.hold, s.far, s.eye);
            self.op(3, &s, 16);
            self.op(1, &s, 32);
            took = self.ray_op(&s, &r);
        }
        took
    }
}

/// r95, switch bit 12 (docs/topics/ray-tracing-off.md "The seen day"), part A: in a room whose lights b957 met none of, a day
/// ray of the second try takes what the camera's picture shows through its opening, kept by the opening's bin (65, above the
/// 24 the title's light is cut at), and half of the outside's while the bin has none: in its first frames, and where the
/// window is out of view, even after the title's 0 filled the bin. One whose first try found probes keeps the title's, and so
/// does every ray with the bit off, with a placed light below the gate or one without light yet, in a room not yet known, with
/// the camera outside, and of another room: each as r94's steps give it, the bins too. A held or cut frame puts nothing.
#[test]
fn a_room_without_lights_takes_the_day_the_picture_shows() {
    let s = Step::new([0.0, 0.0], 0.0, 0.0, NOON, 250.0);
    let on = |flags: u32| Step { flags: SEENDAY | PLACEDGATE | flags, ..s };
    let ray = Ray { room: 0x123, o: [2.0, 0.0], way: 0.0, title: 0.01, word: DAY, met: 0.0 };
    // Half the outside's light, stored by the scale 1/250 (the dome's bins: within 3 % of NOON).
    let half = 0.5 * NOON / 250.0;
    let mut c = Cells::new();
    c.seen_scene(65.0);
    // b957 not run yet, then run in the frame of the change (it may have had the room before): not known; then no light.
    c.ray_frames(s, ray, 1);
    c.latch(&on(0));
    assert_eq!(c.gate(), 0x123 | 1 << 13, "a room just entered: not known");
    c.rig.set_counts(0x1198, &[0x2c1]);
    c.lights(0.0);
    c.latch(&on(0));
    assert_eq!(c.gate(), 0x123 | 1 << 13, "none met in the frame of the change");
    assert_eq!(c.ray_frames(on(0), ray, 1), (0.01, false, false, None), "the title's while the room is not known");
    c.lights(0.0);
    c.latch(&on(0));
    assert_eq!(c.gate(), 0x123, "no light of its own");
    c.latch(&on(0));
    assert_eq!(c.gate(), 0x123, "kept where b957 did not run");
    // The bin starts anew with the picture's (its tag), fills for two frames, and is taken.
    for k in 0..2 {
        let (l, kept, own, thin) = c.ray_frames(on(0), ray, 1);
        assert!(near(l, half, 0.06) && !kept && own && thin.is_none(), "frame {k}: {l} {kept} {own}");
    }
    let (l, kept, own, _) = c.ray_frames(on(0), ray, 3);
    assert!(near(l, 65.0, 0.06) && kept && own, "the picture's: {l} {kept} {own}");
    let bin = (0..16).find(|&b| c.kept(&s, 5, b, 3).1 > 1).expect("its bin");
    let (_, updates, tag, banks) = c.kept(&s, 5, bin, 3);
    assert!(updates >= 2 && tag == OWN | 3 && banks.iter().sum::<u32>() == 32, "{updates} {tag:#x} {banks:?}");
    // Its first try found probes: the title's, and its crossing still feeds the bin. No daylight asked: the title's.
    assert_eq!(c.ray_frames(on(0), Ray { word: FIRST_TRY, ..ray }, 2), (0.01, false, false, None));
    assert_eq!(c.kept(&s, 5, bin, 3).3.iter().sum::<u32>(), 32);
    assert_eq!(c.ray_frames(on(0), Ray { word: 0, ..ray }, 1), (0.01, false, false, None));
    // The window out of view: what was seen last, and nothing put.
    let (l, kept, own, _) = c.ray_frames(on(AWAY), ray, 4);
    assert!(near(l, 65.0, 0.06) && kept && own, "out of view: {l}");
    assert_eq!(c.kept(&s, 5, bin, 3).3, [0, 0], "nothing put");
    // A held frame puts nothing and the bin stays; a cut one begins it again.
    let (l, kept, ..) = c.ray_frames(Step { hold: 4, ..on(0) }, ray, 2);
    assert!(near(l, 65.0, 0.06) && kept && c.kept(&s, 5, bin, 3).3 == [0, 0], "held: {l}");
    let (l, kept, own, _) = c.ray_frames(Step { hold: 4, far: 4, ..on(0) }, ray, 1);
    assert!(near(l, half, 0.06) && !kept && own, "cut: {l}");
    assert_eq!(c.kept(&s, 5, bin, 3), (None, 0, OWN | 3, [0, 0]), "cut: nothing put");

    // The window never in view, its bin first filled with the title's 0.
    let dark = Ray { title: 0.0, ..ray };
    let (l, kept, own, _) = c.ray_frames(s, dark, 4);
    assert!((l, kept, own) == (0.0, true, false) && c.kept(&s, 5, bin, 3).2 == 3, "the title's 0: {l}");
    for k in 0..4 {
        let (l, kept, own, _) = c.ray_frames(on(AWAY), dark, 1);
        assert!(near(l, half, 0.06) && !kept && own, "never 0, frame {k}: {l} {kept}");
    }

    // Between RC_DAY_SEEN (300) and RC_DAY_ASKED (900) part of it, the title's for the rest: half of each at 520, all from 900.
    for (sky, share) in [(520.0, 0.5), (1000.0, 1.0)] {
        let mut c = Cells::new();
        c.seen_scene(65.0);
        c.rig.set_counts(0x1198, &[0x123]);
        let s = Step { sky, ..s };
        let mid = Ray { title: 0.2, ..ray };
        c.ray_frames(s, mid, 2);
        let (l, kept, own, _) = c.ray_frames(Step { sky, ..on(0) }, mid, 1);
        let want = share * 0.5 * sky / 250.0 + (1.0 - share) * 0.2;
        assert!(near(l, want, 0.15) && !kept && own, "an outside of {sky}: {l}, not {want}");
    }

    // Where nothing may change: each against r94's steps, the light and the bins.
    let placed = |flags: u32| Step { flags: SEENDAY | flags, ..s };
    let far_room = Ray { room: 0x2c1, ..ray };
    let code = dxc(include_str!("roomcells_test.hlsl"), true).0;
    for (what, l0, changed, s, ray) in [
        ("bit 12 off", 0.0, false, s, ray),
        ("bit 12 off, the first try's", 0.0, false, s, Ray { word: FIRST_TRY, ..ray }),
        ("bit 12 off, out of view", 0.0, false, Step { flags: AWAY, ..s }, ray),
        ("bit 12 off, the camera outside", 0.0, false, Step { flags: 256, ..s }, Ray { word: 1 << 13, ..ray }),
        ("bit 12 off, off the day", 100.0, false, s, Ray { word: OFF, ..ray }),
        ("a lamp below the gate", 5.0, false, on(0), ray),
        ("a light with none yet", f32::from_bits(1), false, on(0), ray),
        ("a room just entered", 0.0, true, on(0), ray),
        ("without bit 10", 0.0, false, placed(0), ray),
        ("dusk: the outside below RC_DAY_SEEN, no window light met", 0.0, false, Step { sky: 200.0, ..on(0) }, ray),
        ("night", 0.0, false, Step { sky: EVENING, ..on(0) }, ray),
        ("the camera outside", 0.0, false, on(256), Ray { word: 1 << 13, ..ray }),
        ("another room's pixel", 0.0, false, on(0), far_room),
    ] {
        let mut sides = Vec::new();
        for before in [0, BEFORE] {
            let rig = Rig::new();
            let pso = rig.pso(&code);
            let mut c = Cells { rig, pso, n: 0, bits: 0 };
            c.seen_scene(65.0);
            let s = Step { flags: s.flags | before, ..s };
            c.rig.set_counts(0x1198, &[if changed { 0x2c1 } else { 0x123 }]);
            if !changed {
                c.lights(l0);
            }
            c.latch(&s);
            let mut all = vec![c.gate()];
            for k in 0..6 {
                let took = c.ray_frames(s, Ray { title: 6.0 + k as f32, ..ray }, 1);
                assert!(!took.2 && took.3.is_none(), "{what}: {took:?}");
                all.push(took.0.to_bits());
                all.push(u32::from(took.1));
            }
            for place in [5, 6] {
                for bin in 0..16 {
                    let (l, updates, tag, banks) = c.kept(&Step { flags: 0, ..s }, place, bin, if place == 5 { 3 } else { 8 });
                    assert!(tag & OWN == 0 || (place == 5 && ray.room != 0x123), "{what}: the title's bins");
                    all.extend([l.map_or(0, f32::to_bits), updates, tag, banks[0], banks[1]]);
                }
            }
            sides.push(all);
        }
        assert_eq!(sides[0], sides[1], "{what}");
    }
}

/// r95, switch bit 12, part B (roomcells.hlsli `rc_thin_ray`): where the room's lights pass the day gate, the ray 120 of a
/// probe with the title's flag, within 0.3 m of an opening of the camera's room on either side of its plane, takes the light
/// the opening's bin holds in full: the picture's, put there by the rays the gate took off the day (they take nothing). Half
/// of the outside's before. Not ray 119, nor a probe without the flag, 0.5 m away, beside the opening, pointing in, of
/// another room; nor one that met something past the plane, or the sky; nor with the gate shut or the bit off.
#[test]
fn a_blind_in_an_opening_takes_the_day_behind_it() {
    let s = Step::new([0.0, 0.0], 0.0, 0.0, NOON, 250.0);
    let on = Step { flags: SEENDAY, ..s };
    let half = 0.5 * NOON / 250.0;
    let mut c = Cells::new();
    c.seen_scene(65.0);
    c.rig.set_counts(0x1198, &[0x123]);
    c.lights(100.0);
    c.latch(&on);
    assert_eq!(c.gate(), 0x123 | 1600 << 13);
    let thin = Ray { room: 0x123, o: [2.9, 0.0], way: 0.0, title: 0.01, word: FLAGGED | 120 << 18, met: 0.0 };
    c.ray_frames(on, thin, 2);
    let l = c.ray_op(&on, &thin).3.expect("a thin ray");
    assert!(near(l, half, 0.06), "its opening's light not known yet: {l}");
    // The rays off the day put what the picture shows there and take nothing.
    let off = Ray { o: [2.0, 0.0], word: OFF, ..thin };
    assert_eq!(c.ray_frames(on, off, 4), (0.01, false, false, None));
    let light = |c: &mut Cells, s: &Step, r: Ray| c.ray_op(s, &r).3;
    for (what, r) in [
        ("0.1 m before it", thin),
        ("0.1 m past it", Ray { o: [3.1, 0.0], ..thin }),
        ("ray 127", Ray { word: FLAGGED | 127 << 18, ..thin }),
        ("a pixel of no room", Ray { room: 0, ..thin }),
        ("a pixel of the rooms' last numbers", Ray { room: 8190, ..thin }),
        ("the blind itself met", Ray { met: 0.15, ..thin }),
    ] {
        let l = light(&mut c, &on, r).unwrap_or_else(|| panic!("{what}: none"));
        assert!(near(l, 65.0, 0.06), "{what}: {l}");
    }
    for (what, s, r) in [
        ("ray 119", on, Ray { word: FLAGGED | 119 << 18, ..thin }),
        ("no flag", on, Ray { word: 120 << 18, ..thin }),
        ("0.5 m away", on, Ray { o: [2.5, 0.0], ..thin }),
        ("0.5 m past it", on, Ray { o: [3.5, 0.0], ..thin }),
        ("beside it", on, Ray { o: [2.9, 1.2], ..thin }),
        ("pointing in", on, Ray { way: std::f32::consts::PI, ..thin }),
        ("another room's", on, Ray { room: 0x2c1, ..thin }),
        ("what stands 2 m behind it", on, Ray { met: 2.1, ..thin }),
        ("the sky met", on, Ray { word: thin.word | 1 << 25, ..thin }),
        ("the bit off", s, thin),
        ("the camera outside", Step { flags: SEENDAY | 256, ..s }, thin),
    ] {
        assert_eq!(light(&mut c, &s, r), None, "{what}");
    }
    // Held: the bin stays and is taken; nothing is put.
    c.ray_frames(Step { hold: 4, ..on }, off, 2);
    assert!(near(light(&mut c, &on, thin).expect("held"), 65.0, 0.06));
    assert!((0..16).all(|b| c.kept(&s, 5, b, 3).3 == [0, 0]), "nothing put");
    // A lamp below the gate, and a room without a light: no thin ray.
    for l0 in [5.0, 0.0] {
        c.lights(l0);
        c.latch(&on);
        assert_eq!(light(&mut c, &Step { flags: SEENDAY | PLACEDGATE, ..s }, thin), None, "L0 {l0}");
    }
}

/// r96, r97: the switch's bits 4 and 15 (flatfill, lampcap) and, with [`DAYCELLS`], the settled daylight (rc_settle), every op.
const SETTLES: u32 = 1 << 25;
const FLATFILL: u32 = 1 << 26;
const LAMPCAP: u32 = 1 << 27;

impl Cells {
    /// A word of the state past COUNTS_BYTES, all that [`Rig::counts`] reads.
    fn state(&mut self, at: u32) -> u32 {
        // SAFETY: an open list, live buffers: 4 bytes of the state's STATE_BYTES, the first 4 of the copy's COUNTS_BYTES.
        unsafe { self.rig.card.list.CopyBufferRegion(&self.rig.back.0, 0, &self.rig.counts, u64::from(at), 4) };
        self.rig.card.run();
        word(self.rig.back.1, 0)
    }
}

/// r96, switch bits 4 and 15 (roomcells.hlsli `rc_fill_light`; docs/topics/ray-tracing-off.md "Indoors"): a cell beside a lamp,
/// here at 20 times its room's mean light, gives a ray all of it without the bits, 4 times the mean with 15, the mean with 4,
/// at night; by day all three give its own. Only where it gave less, at night, does the ray count as capped.
#[test]
fn a_lamp_s_cell_gives_its_room_s_light_times_four_at_most_by_night() {
    let mut c = Cells::new();
    let lamp = Step { cells: 1, ..Step::new(A, 5.0, 5.0, EVENING, 1.0) };
    c.frames(Step::new(B, 0.1, 0.1, EVENING, 1.0), 40);
    c.frames(lamp, 40);
    let take = |c: &mut Cells, bits: u32, s: &Step| {
        c.bits = bits;
        let (l, m) = c.ray(s, 5.0);
        let capped = word(c.rig.out.1, 7) == 1;
        c.bits = 0;
        (l.expect("a cell"), m.expect("the room's light"), capped)
    };
    let (own, mean, capped) = take(&mut c, 0, &lamp);
    assert!(near(own, 5.0, 0.05) && near(own / mean, 20.0, 0.1) && !capped, "no bit: {own} of a mean of {mean}, {capped}");
    for (what, bits, want) in [("bit 15", LAMPCAP, 4.0 * mean), ("bit 4", FLATFILL, mean), ("both: bit 4's", FLATFILL | LAMPCAP, mean)] {
        let (l, _, capped) = take(&mut c, bits, &lamp);
        assert!(near(l, want, 0.02) && capped, "{what}: {l}, not {want}, {capped}");
    }
    // A cell below the cap: its own light with 15, uncounted.
    let wall = Step::new(B, 0.1, 0.1, EVENING, 1.0);
    let (l, _, capped) = take(&mut c, LAMPCAP, &wall);
    assert!(near(l, 0.1, 0.05) && !capped, "a wall: {l} {capped}");
    // The sun comes up, nobody looking.
    let noon = Step { cells: 0, ..Step::new(A, 5.0, 5.0, NOON, 250.0) };
    c.frames(noon, 120);
    for bits in [0, LAMPCAP, FLATFILL] {
        let (l, mean, capped) = take(&mut c, bits, &noon);
        assert!(near(l, 5.0, 0.05) && l > 10.0 * mean && !capped, "by day, {bits:#x}: {l} of {mean}, {capped}");
    }
}

/// C3HUNT: before the first inside mark a surface still being seen can answer, without contributing to its room.
#[test]
fn room_ready_provisional_fill_requires_a_current_surface() {
    let noon = Step::new(A, 12.0, 12.0, NOON, 250.0);
    let view = Step::new(A, 33.0, 33.0, NOON, 250.0);
    let mut c = Cells::with(DAYCELLS | SETTLES);
    c.rig.set_counts(0x1198, &[noon.room | 1600 << 13, 0, 3 | 480 << 2]);
    c.frames(noon, 40);
    assert!(near(c.fill(&view, 5.0).0, 33.0, 0.02), "within RC_QUIET");
    c.frames(noon, 64);
    let midway = c.fill(&view, 5.0).0; // the ray sees tick 105, halfway from 45 to 165
    assert!(near(midway, 22.5, 0.03), "provisional halfway: {midway}");
    c.frames(noon, 64);
    assert!(near(c.fill(&view, 5.0).0, 12.0, 0.03), "current light");
    assert_eq!(c.room(noon.room).0, 0, "still ineligible");
    c.frames(Step { cells: 0, ..noon }, 12);
    assert!(near(c.fill(&view, 5.0).0, 33.0, 0.02), "no longer current");
}

/// C3HUNT: the camera's first daylight answer blends from its view, with the cell and its room learning normally.
#[test]
fn room_ready_blends_only_a_cold_rooms_first_daylight() {
    const ARRIVAL: u32 = super::NORT_FLAGS_AT + 8;
    let noon = Step::new(A, 12.0, 12.0, NOON, 250.0);
    let view = Step::new(A, 33.0, 33.0, NOON, 250.0);
    let mut c = Cells::with(DAYCELLS | SETTLES);
    // Start near the end of the wait. The door is open but no surface has its inside mark.
    c.rig.set_counts(0x1198, &[noon.room | 1600 << 13, 0, 3 | 480 << 2]);
    c.n = 450;
    c.frames(noon, 28);
    assert_eq!(c.room(noon.room).0, 0);
    assert_eq!((c.state(ARRIVAL), c.state(ARRIVAL + 4)), (noon.room, 480));
    c.n += 1; // No dispatch at tick 479.
    c.frames(noon, 2);
    assert_eq!(c.room(noon.room).0, 10, "learning does not wait for the blend");
    let (a, unlearnt) = c.fill(&view, 5.0);
    assert!(!unlearnt && near(a, 12.0, 0.03), "first mark keeps the provisional light: {a}");
    let black = Step::new(A, 0.0, 0.0, NOON, 250.0);
    assert!(near(c.fill(&black, 5.0).0, 12.0, 0.03), "no view to blend from");
    c.frames(noon, 48);
    c.frames(Step { cells: 0, ..noon }, 10); // no current sample: the ordinary first-mark blend
    let mid = c.fill(&view, 5.0).0; // the ray sees tick 540
    assert!(near(mid, 22.5, 0.03), "halfway: {mid}");
    // At night the same still-current room and tick cannot bring the view's daylight back.
    let sky = c.state(0x1188); // RC_HEAD_AT + 8, the next ray's even sky bank
    c.rig.set_counts(0x1188, &[EVENING.to_bits()]);
    let night = c.fill(&view, 5.0).0;
    c.rig.set_counts(ARRIVAL, &[0, 0]);
    assert_eq!(night, c.fill(&view, 5.0).0);
    c.rig.set_counts(0x1188, &[sky]);
    for pair in [[noon.room + 32, 480], [noon.room, 479], [0, 0]] {
        c.rig.set_counts(ARRIVAL, &pair);
        assert!(near(c.fill(&view, 5.0).0, 12.0, 0.03), "another room, stale or absent: {pair:?}");
    }
    c.rig.set_counts(ARRIVAL, &[noon.room, 480]);
    c.frames(noon, 60);
    assert!(near(c.fill(&view, 5.0).0, 12.0, 0.03), "done at tick 600");

    // Another gate opening does not take a room back to the view after it has learned the day.
    c.rig.set_counts(0x11a0, &[3 | 610 << 2]);
    c.frames(noon, 12);
    assert_eq!(c.state(ARRIVAL), 0);
    assert!(near(c.fill(&view, 5.0).0, 12.0, 0.03));
    c.rig.set_counts(ARRIVAL, &[noon.room, 480]);
    c.n = 0xff_ffff;
    c.frames(noon, 1);
    assert_eq!(c.state(ARRIVAL), 0, "a receipt cannot survive the 24-bit tick wrap");
}

/// r97, switch bit 7 (roomcells.hlsli `rc_settle`, RC_LIT_INSIDE; docs/topics/ray-tracing-off.md "Indoors"): with the
/// camera in a room a cell answers by day only once it got light 480 frames or more after the camera came in or the day gate
/// opened, and then holds that light alone: not a day load's hot first seconds'. From the open gate to a shut one nothing
/// waits; a doorway, a gate not known yet or another room's leave the state. From outside the cells answer by the light they got
/// from outside, which does not count once inside.
#[test]
fn a_cell_answers_by_the_settled_day_alone() {
    let (open, shut, unknown) = (0x123 | 1600 << 13, 0x123 | 80 << 13, 0x123 | 1 << 13);
    let noon = |at: [f32; 2], light: f32| Step::new(at, light, light, NOON, 250.0);
    let none = |flags: u32| Step { cells: 0, flags, ..noon(A, 33.0) };
    const AT: u32 = 0x11a0;

    let mut c = Cells::with(DAYCELLS | SETTLES);
    c.rig.set_counts(0x1198, &[unknown]);
    c.frames(none(0), 3);
    assert_eq!(c.state(AT), 0, "the gate not known yet");
    c.rig.set_counts(0x1198, &[0x2c1 | 1600 << 13]);
    c.frames(none(0), 1);
    assert_eq!(c.state(AT), 0, "another room's gate");
    c.rig.set_counts(0x1198, &[open]);
    c.frames(Step { room: 0, ..none(0) }, 1);
    assert_eq!(c.state(AT), 0, "a doorway");
    c.frames(noon(A, 600.0), 1);
    let from = c.n + 480;
    assert_eq!(c.state(AT), 3 | from << 2, "the gate open: from 480 frames on");
    c.frames(noon(A, 600.0), 100);
    assert_eq!(c.state(AT), 3 | from << 2, "no step without a change");
    let (l, unlearnt) = c.fill(&noon(A, 33.0), 5.0);
    assert!(near(l, 33.0, 0.02) && unlearnt, "lit in the first 100 frames: the view's mean, not {l} {unlearnt}");
    let left = from + 1 - c.n;
    c.frames(none(0), left);
    let (l, unlearnt) = c.fill(&noon(A, 33.0), 5.0);
    assert!(near(l, 33.0, 0.02) && unlearnt && c.ray(&noon(A, 33.0), 5.0).1.is_none(), "settled, not seen since: {l} {unlearnt}");
    c.frames(noon(A, 12.0), 1);
    c.frames(none(0), 1);
    let (l, unlearnt) = c.fill(&noon(A, 33.0), 5.0);
    assert!(near(l, 12.0, 0.03) && !unlearnt, "seen once settled: the new light alone, not {l} {unlearnt}");
    assert_eq!(c.room(0x123).0, 10, "its cells count in the room's light");

    // Into a room whose gate is shut: no wait, and back to an open one a new one.
    c.rig.set_counts(0x1198, &[shut]);
    c.frames(none(0), 1);
    assert_eq!(c.state(AT), 2 | from << 2, "open to shut");
    assert!(!c.fill(&noon(A, 33.0), 5.0).1, "still settled");
    c.rig.set_counts(0x1198, &[open]);
    c.frames(none(0), 1);
    assert_eq!(c.state(AT), 3 | (c.n + 480) << 2, "shut to open");
    let back = c.state(AT);

    // Outside: no wait, and no gate asked; by the light from outside, and not by it once inside.
    c.rig.set_counts(0x1198, &[0]);
    c.frames(Step { flags: 256, ..noon(B, 80.0) }, 40);
    assert_eq!(c.state(AT), 1 | back & !3, "outside");
    let (l, unlearnt) = c.fill(&Step { flags: 256, ..noon(B, 33.0) }, 5.0);
    assert!(near(l, 80.0, 0.05) && !unlearnt, "from outside: {l} {unlearnt}");
    c.rig.set_counts(0x1198, &[open]);
    c.frames(none(0), 60); // (The room's mean goes a tenth of the way a frame.)
    let (l, unlearnt) = c.fill(&noon(B, 33.0), 5.0);
    assert!(near(l, 12.0, 0.05) && unlearnt, "inside: the room's settled light (A's), not {l} {unlearnt}");

    // Without the step (r94's bit 7) the hot first light stays.
    let mut c = Cells::with(DAYCELLS);
    c.frames(noon(A, 600.0), 100);
    c.frames(none(0), 400);
    c.frames(noon(A, 12.0), 1);
    c.frames(none(0), 1);
    let l = c.fill(&noon(A, 33.0), 5.0).0;
    assert!(l > 300.0, "r94's: {l}");
}

/// r97, switch bit 7 (roomcells.hlsli `rc_window`): an opening's light on a surface by place and normal, A cos cos / (pi d2 + A):
/// 0.137 from 2 m2 2 m off, facing it; none facing away, from behind its plane, or of another room's opening.
#[test]
fn an_opening_lights_what_faces_it() {
    let mut c = Cells::new();
    c.seen_scene(65.0);
    let mut lit = |room: u32, o: [f32; 2], way: f32| {
        let user = [9, room, o[0].to_bits(), o[1].to_bits(), 0, way.to_bits(), 1f32.to_bits(), 0];
        let pso = c.pso.clone();
        c.rig.run(&pso, user, [1, 1, 1], 1);
        f32::from_bits(word(c.rig.out.1, 0))
    };
    use std::f32::consts::PI;
    let facing = lit(0x123, [1.0, 0.0], 0.0);
    assert!((facing - 2.0 / (4.0 * PI + 2.0)).abs() < 1e-4 && (facing - 0.137).abs() < 1e-3, "{facing}");
    let turned = lit(0x123, [1.0, 0.0], PI / 3.0);
    assert!((turned - 0.5 * facing).abs() < 1e-4, "60 degrees off: {turned}");
    for (what, room, o, way) in [
        ("facing away", 0x123, [1.0, 0.0], PI),
        ("behind its plane", 0x123, [5.0, 0.0], PI),
        ("another room's", 0x124, [1.0, 0.0], 0.0),
    ] {
        assert_eq!(lit(room, o, way), 0.0, "{what}");
    }
}

/// r97, switch bit 5 (openings.hlsli `nort_look`, 06bb; docs/topics/ray-tracing-off.md "Indoors"): what a reflected ray meets in the
/// opening it leaves by: where the camera sees the crossing, what stands there (a blind: shut, with the last lit picture's light
/// of it) or the open; where something hides it, what is seen above or below in the same column; where nothing of the column is
/// seen, what was learnt there last, for that opening alone (its tag); else not known.
#[test]
fn a_reflected_ray_meets_what_stands_in_the_opening() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint room; float ox; float oy; float oz; float ax; float ay; float az; uint pad; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         #include \"openings.hlsli\"\n\
         #include \"roomcells.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {{\n\
           GiCtx c = (GiCtx)0;\n\
           c.valid = true;\n\
           c.r0 = float3(0.0f, -1.0f, 0.0f);\n\
           c.r1 = float3(0.0f, 0.0f, 1.0f);\n\
           c.r2 = float3(1.0f, 0.0f, 0.0f);\n\
           c.m0 = float3(0.0f, 0.0f, 1.0f);\n\
           c.m1 = float3(-1.0f, 0.0f, 0.0f);\n\
           c.m2 = float3(0.0f, 1.0f, 0.0f);\n\
           c.c8 = 1.0f;\n\
           c.dims = float2(64.0f, 64.0f);\n\
           c.dtex = uint2(64u, 64u);\n\
           c.rtex = uint2(32u, 32u);\n\
           c.decode = 2.0f;\n\
           NortLook l = nort_look(c, room, float3(ox, oy, oz), float3(ax, ay, az));\n\
           float light = (l.now && (l.sees == 1u)) ? rc_day_seen(c, l.p).x : -2.0f;\n\
           out_words.Store4(0, uint4(l.crossed ? 1u : 2u, l.sees, l.now ? 1u : 2u, asuint(light)));\n\
           out_words.Store(16, asuint(l.p.z));\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    // A door 2 x 2 m, 3 m east of the camera (which looks at it, the screen 6 x 6 m there), its outside beyond it; its blind
    // drawn over y 0.3 to 1.
    let door = |tag: u32| Opening { corner: [3.0, -1.0, -1.0], edges: [[0.0, 2.0, 0.0], [0.0, 0.0, 2.0]], room: 0x1a3, place: 5, tag };
    // What the picture shows: the place on the door's plane of a texel of n; `hidden`: someone stands 1.5 m off below this height.
    let scene = |rig: &mut Rig, hidden: f32, blind: [f32; 2]| {
        let at = |x: u32, y: u32, n: f32| [3.0 - 6.0 * (x as f32 + 0.5) / n, 3.0 - 6.0 * (y as f32 + 0.5) / n];
        let drawn = move |y: f32| y > blind[0] && y < blind[1];
        rig.texture_in(DEPTH, [64, 64], false, move |x, y| {
            let [side, up] = at(x, y, 64.0);
            [if up < hidden { 1.0 / 1.5 } else if drawn(side) { 1.0 / 3.1 } else { 0.0 }, 0.0, 0.0, 0.0]
        });
        rig.texture_in(INPUTS_AT, [32, 32], false, move |x, y| [if drawn(at(x, y, 32.0)[0]) { 5.0 } else { 65.0 }; 4]);
        rig.texture_none(INPUTS_AT + 2);
    };
    // A ray from the floor 2 m before the door, through it at (y, z), twice: (crossed, sees, now, the picture's light, its height).
    let look = |rig: &mut Rig, room: u32, y: f32, z: f32| {
        let user = [room, 1f32.to_bits(), y.to_bits(), (-0.9f32).to_bits(), 2f32.to_bits(), 0, (z + 0.9).to_bits(), 0];
        rig.run(&pso, user, [1, 1, 1], 2);
        let w = |k: usize| word(rig.out.1, k);
        (w(0) == 1, w(1), w(2) == 1, f32::from_bits(w(3)), f32::from_bits(w(4)))
    };
    let (blind, pane, unseen) = (0.6, -0.6, -0.2);
    rig.set_openings(&[door(3)]);
    scene(&mut rig, -9.0, [0.3, 1.0]);
    let (crossed, sees, now, light, _) = look(&mut rig, 0x1a3, blind, 0.2);
    assert!(crossed && sees == 1 && now && near(light, 10.0, 0.01), "the blind: {crossed} {sees} {now} {light}");
    let (crossed, sees, now, ..) = look(&mut rig, 0x1a3, pane, 0.2);
    assert_eq!((crossed, sees, now), (true, 2, true), "the pane");
    for (what, room, y) in [("beside the door", 0x1a3, -1.5), ("another interior's", 0x1c3, pane)] {
        assert_eq!(look(&mut rig, room, y, 0.2).1, 0, "{what}");
    }
    // Someone stands before the crossing: the column above him says it.
    scene(&mut rig, 0.1, [0.3, 1.0]);
    for (what, y, want) in [("the blind", blind, 1), ("the pane", pane, 2)] {
        let (crossed, sees, now, _, up) = look(&mut rig, 0x1a3, y, -0.5);
        assert!(crossed && sees == want && now && up > 0.0 && up < 0.5, "{what}, hidden: {crossed} {sees} {now} at {up}");
    }
    // Nothing of the door seen: what was learnt, at any height, where it was seen.
    scene(&mut rig, 9.0, [0.3, 1.0]);
    for (what, y, want) in [("the blind", blind, 1), ("the pane", pane, 2), ("a column never seen", unseen, 0)] {
        for z in [-0.5, 0.2, 0.8] {
            let (crossed, sees, now, ..) = look(&mut rig, 0x1a3, y, z);
            assert_eq!((crossed, sees, now), (true, want, false), "{what}, learnt, at {z}");
        }
    }
    // The blind drawn over the pane too, and up again over its own part: learnt anew.
    scene(&mut rig, -9.0, [-1.0, 0.3]);
    assert_eq!((look(&mut rig, 0x1a3, pane, 0.2).1, look(&mut rig, 0x1a3, blind, 0.2).1), (1, 2));
    scene(&mut rig, 9.0, [0.3, 1.0]);
    assert_eq!((look(&mut rig, 0x1a3, pane, 0.2).1, look(&mut rig, 0x1a3, blind, 0.2).1), (1, 2), "learnt anew");
    // Another opening in the place: nothing known of it, and once it is seen nothing of the first is.
    rig.set_openings(&[door(4)]);
    assert_eq!(look(&mut rig, 0x1a3, pane, 0.2).1, 0, "another tag");
    scene(&mut rig, -9.0, [0.3, 1.0]);
    assert_eq!(look(&mut rig, 0x1a3, pane, 0.2).1, 2);
    scene(&mut rig, 9.0, [0.3, 1.0]);
    assert_eq!((look(&mut rig, 0x1a3, pane, 0.2).1, look(&mut rig, 0x1a3, blind, 0.2).1), (2, 0), "its own alone");
    rig.set_openings(&[door(3)]);
    assert_eq!((look(&mut rig, 0x1a3, pane, 0.2).1, look(&mut rig, 0x1a3, blind, 0.2).1), (0, 0), "the first's is forgotten");
}

/// CS_TemporalResolve1_Alpha 34992f2b65a789a5 without ray tracing (`docs/topics/ray-tracing-off.md` "The phone's glass";
/// phone63, glass): where the title would store black for a pixel with a see-through layer, the pass stores this frame's
/// light about it (tr1fill.hlsli `nort_fill`): the mean of the half-size samples (table +448) with light, of a layer
/// (class word at +192 not 0xFFFFFFFF) within 10 % of the pixel's view depth, on the nearest ring of 1-8 half-size
/// texels that has one (glass71: no farther, a ring of 16 is none), times the title's filter's scale and the store's
/// (words 0 and 1 at the other table's +704); with none, the history (+288) where
/// the title reprojects the pixel to (its 2 x 2 with light), decoded (word 0 at the other's +1088), scaled (glass73: not
/// halved); never the history at the pixel's own place (it trailed the door's frame, pictures 17, 18). None: the title's
/// black. The light packs as the title packs it (R9G9B9E5 in a word, 0 for none). The file calls it at the title's three black
/// stores, counts a fill of one kind only, and adds its counters' right sides first. glass71: a miss reprojects at the
/// pane (distance 0) where the pane lies 1 m or more off, else at the title's 10000 (`nort_miss_t`), at all four
/// samples; every pixel with a layer counts whether the title found its history. glass73: the rings by the title's half
/// size (256 x 64 here) in views made larger (384 x 96, a render scale; by the views' own size the rings read 1.5 times
/// the pixel's place: every lit ring figure below fails, the halved history too), and a lit store below a quarter of
/// this frame's light about the pixel takes that light (`nort_floor`, at the title's two lit stores). glass76 (sparkles
/// on glass, c3nort74play): that light is the mean as the title's filter weighs its samples (u / (1 + luma(u) x k),
/// turned back as its store turns its blend; k 1: 8.4, not the linear 9), the brightest of 3 or more left out (a ring of
/// 2, 2, 2 and 1000 is 2, not 251.5), of 2 samples or more for the floor (one sample alone leaves the store); a store
/// over 4 times that light is a speck (counted), and where glass73's floor would have stored one is counted too.
/// glass-check76: the title's speck (also over every sample but the brightest) is scaled down to that sample's luma.
/// glass77 (white squares where Jason uncovers glass, c3nort76play): the fill takes 2 samples or more, never one (else
/// the history, else black), and a lit store the title found no history for that is a speck by the floor's test takes
/// the pane's light about it (`nort_uncovered`; glass-check77: only a speck, not the floor's clamp; any other store, a
/// highlight of two samples too, stays for the floor; with one sample or none it stays).
#[test]
fn an_empty_alpha_sample_takes_this_frame_s_light() {
    let source = "cbuffer C : register(b0, space0) { uint table; uint other; float2 uv; float2 t; float d; uint flags; };\n\
         ByteAddressBuffer table_lists : register(t252, space1);\n\
         ByteAddressBuffer view_shifts : register(t253, space1);\n\
         ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }\n\
         Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }\n\
         RWByteAddressBuffer o : register(u0, space0);\n\
         #include \"tr1fill.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() {\n\
           float3 c;\n\
           uint from;\n\
           bool ok = nort_fill(table, other, uv, float2(256.0f, 64.0f), flags >> 1u, float2(512.0f, 128.0f), d, 1.0f, 1.0f, 0.0f, t, (flags & 1u) != 0u, c, from);\n\
           o.Store4(0, uint4(from, asuint(c)));\n\
           o.Store2(16, uint2(nort_pack(c), ok ? 1u : 0u));\n\
         }\n";
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(source, false).0);
    // The pass's table at 0x400 (half-size light at view 1, class words at 2, both 384 x 96 views of which the title's half
    // size 256 x 64 is used; history at 3), the layers' depths at view 4
    // (full size 512 x 128, read at 512 x 128 times the uv), the other table at 0x800 (decode 0.5; at +704 the filter's scale 0.5 and
    // the store's 6: this frame's light x 3, the history's x 3) and
    // one at 0xc00 whose decode is 0.
    let (table, other, dark) = (0x400u32, 0x800u32, 0xc00u32);
    rig.place(table, 448, 1);
    rig.place(table, 192, 2);
    rig.place(table, 288, 3);
    rig.place(other, 1088, 5);
    rig.place(other, 704, 6);
    rig.place(dark, 1088, 7);
    rig.place(dark, 704, 6);
    rig.buffer_in(5, true, &[0.5f32.to_bits(), 0, 0, 0]);
    rig.buffer_in(6, true, &[0.5f32.to_bits(), 6.0f32.to_bits(), 0, 0]);
    rig.buffer_in(7, true, &[0, 0, 0, 0]);
    let no_layer = f32::from_bits(u32::MAX);
    rig.texture_in(1, [384, 96], false, |x, y| match (x, y) {
        (33, 32) => [1.0, 2.0, 3.0, 0.0],
        (31, 32) => [100.0, 100.0, 100.0, 0.0], // another pane (depth below)
        (32, 33) => [50.0, 50.0, 50.0, 0.0],    // no layer (class word below)
        (33, 33) => [f32::NAN, 1.0, 1.0, 0.0],
        (104, 32) => [2.0, 2.0, 2.0, 0.0],
        (88, 24) => [4.0, 4.0, 4.0, 0.0],
        (112, 32) => [100.0, 100.0, 100.0, 0.0], // a farther ring
        (0, 2) | (2, 0) => [1.0, 1.0, 1.0, 0.0],
        (228, 32) => [1.0, 1.0, 1.0, 0.0],
        (191..=193, 15) => [2.0, 2.0, 2.0, 0.0], // glass76: about (192, 16) three of 2 and a firefly
        (191, 16) => [1000.0, 1000.0, 1000.0, 0.0],
        // glass-check76: about (192, 48) six of 2 and a highlight of two samples of 1000.
        (191..=193, 47) | (191..=193, 49) => [2.0, 2.0, 2.0, 0.0],
        (191, 48) | (193, 48) => [1000.0, 1000.0, 1000.0, 0.0],
        // glass77: about (64, 48) two of the same pane, another pane's, one of no layer and a NaN.
        (65, 48) => [1.0, 2.0, 3.0, 0.0],
        (64, 47) => [3.0, 2.0, 1.0, 0.0],
        (63, 48) => [100.0, 100.0, 100.0, 0.0], // another pane (depth below)
        (64, 49) => [50.0, 50.0, 50.0, 0.0],    // no layer (class word below)
        (65, 49) => [f32::NAN, 1.0, 1.0, 0.0],
        _ => [0.0; 4],
    });
    rig.texture_in(2, [384, 96], false, |x, y| if (x, y) == (32, 33) || (x, y) == (64, 49) { [no_layer, 0.0, 0.0, 0.0] } else { [0.0; 4] });
    rig.texture_in(3, [512, 128], false, |x, y| match (x, y) {
        (320, 64) => [2.0, 4.0, 6.0, 0.0],
        (320, 65) => [-1.0, 1.0, 1.0, 0.0],
        (321, 65) => [4.0, 0.0, 2.0, 0.0],
        (448..=449, 64..=65) => [9.0, 9.0, 9.0, 0.0], // the history at (224, 32)'s own place
        _ => [0.0; 4],
    });
    // View depth 1 / (1 - d): 0.5 is 2 m, 0.75 is 4 m.
    rig.texture_in(4, [512, 128], false, |x, y| [0.0, if [(31, 32), (63, 48)].contains(&(x / 2, y / 2)) { 0.75 } else { 0.5 }, 0.0, 0.0]);
    let decode = |w: u32| {
        let unit = 2f32.powi((w >> 27) as i32 - 24);
        [w & 511, (w >> 9) & 511, (w >> 18) & 511].map(|m| m as f32 * unit)
    };
    // The full-size pixel of half-size texel h, its layer's device depth, the title's history place and whether it is on
    // the view: where it came from (1 this frame, 2 the history, 0 none), the light, its packing.
    let mut at = |o: u32, h: [u32; 2], d: f32, t: [f32; 2], on: bool| {
        let uv = [((2 * h[0]) as f32 + 0.5) / 512.0, ((2 * h[1]) as f32 + 0.5) / 128.0];
        let user = [table, o, uv[0].to_bits(), uv[1].to_bits(), t[0].to_bits(), t[1].to_bits(), d.to_bits(), (4 << 1) | u32::from(on)];
        rig.run(&pso, user, [1, 1, 1], 1);
        let w: Vec<u32> = (0..6).map(|k| word(rig.out.1, k)).collect();
        assert_eq!(w[5] == 1, w[0] != 0, "ok and from agree");
        (w[0], [f32::from_bits(w[1]), f32::from_bits(w[2]), f32::from_bits(w[3])], w[4])
    };
    let off = [10.0, 10.0]; // a history place without light
    // The first ring: the samples of light of the same pane; another pane's, one of no layer and a NaN left out.
    let (from, c, w) = at(other, [64, 48], 0.5, off, true);
    assert_eq!((from, c), (1, [6.0, 6.0, 6.0]));
    assert_eq!(decode(w), [6.0, 6.0, 6.0], "{w:#x}");
    // glass77: one sample alone fills nothing (before glass77 (32, 32) took (33, 32)'s 3, 6, 9, and the pixel on the
    // other pane that pane's sample alone, 300: a pane just uncovered filled a block from one sample).
    assert_eq!(at(other, [32, 32], 0.5, off, true), (0, [0.0; 3], 0), "one sample is no neighbourhood");
    assert_eq!(at(other, [32, 32], 0.75, off, true), (0, [0.0; 3], 0), "the other pane's one sample");
    assert_eq!(at(other, [64, 48], 0.75, off, true), (0, [0.0; 3], 0), "the other pane's one sample");
    // Nothing on rings 1-4: ring 8's two (their mean), not ring 16's.
    let (from, c, _) = at(other, [96, 32], 0.5, off, true);
    assert_eq!((from, c), (1, [9.0, 9.0, 9.0]));
    // glass71: light only on ring 16 ((88, 24) from (88, 40)) is none: no fill carries a far light over a block.
    assert_eq!(at(other, [88, 40], 0.5, off, true), (0, [0.0; 3], 0), "ring 16 is not looked at");
    // At the view's corner the rings' taps off it are none: ring 2's (0, 2) and (2, 0).
    assert_eq!(at(other, [2, 2], 0.5, off, true).1, [3.0, 3.0, 3.0]);
    // One sample of this frame nearby (glass77: none), the history at the pixel's own place lit: the history where the
    // title reprojects to, never the place's.
    let (from, c, _) = at(other, [224, 32], 0.5, [320.25, 64.5], true);
    assert_eq!((from, c), (2, [9.0, 6.0, 12.0]), "not the 27 of the history at its own place");
    // No light on any ring: the history where the title reprojects to, its 2 x 2's lit mean (3, 2, 4) x decode 0.5 x
    // the store's 6 (not the filter's 0.5: that is this frame's light's), not halved (glass73).
    let (from, c, w) = at(other, [160, 32], 0.5, [320.25, 64.5], true);
    assert_eq!((from, c), (2, [9.0, 6.0, 12.0]));
    assert_eq!(decode(w), [9.0, 6.0, 12.0], "{w:#x}");
    // Off the view (the title's test), a decode of 0, no light there, or no layer depth: the title's black.
    for (o, h, d, t, on) in [
        (other, [160, 32], 0.5, [320.25, 64.5], false),
        (dark, [160, 32], 0.5, [320.25, 64.5], true),
        (other, [160, 32], 0.5, off, true),
        (other, [32, 32], 0.0, off, true),
    ] {
        assert_eq!(at(o, h, d, t, on), (0, [0.0; 3], 0), "{o:#x} {h:?} {d} {t:?} {on}: nothing, packed as the title packs 0");
    }
    // glass76: three samples of 2 and one of 1000 on the first ring: the brightest is left out (2 x 3, not 251.5 x 3).
    let (from, c, w) = at(other, [192, 16], 0.5, off, true);
    assert_eq!((from, c, decode(w)), (1, [6.0; 3], [6.0; 3]), "a firefly never carries the ring");
    // glass76: the title's weight of a sample's luma (k 1): ring 8's 2 and 4 (x 0.5: 1 and 2) weigh 1/2 and 2/3, their
    // mean 7/12 turned back is 1.4, x 6: 8.4, not the linear 9.
    let weighed = source.replace("1.0f, 1.0f, 0.0f, t,", "1.0f, 1.0f, 1.0f, t,");
    assert!(weighed.contains("1.0f, 1.0f, 1.0f, t,"), "{weighed}");
    let weighed = rig.pso(&dxc(&weighed, false).0);
    let uv = [(192.0f32 + 0.5) / 512.0, (64.0f32 + 0.5) / 128.0];
    rig.run(&weighed, [table, other, uv[0].to_bits(), uv[1].to_bits(), off[0].to_bits(), off[1].to_bits(), 0.5f32.to_bits(), (4 << 1) | 1], [1, 1, 1], 1);
    let c: Vec<f32> = (1..4).map(|k| f32::from_bits(word(rig.out.1, k))).collect();
    assert_eq!(word(rig.out.1, 0), 1);
    assert!(c.iter().all(|v| (v - 8.4).abs() < 1e-3), "{c:?}: the title's weighed mean");

    // The packing: exact on the shared exponent's steps, clamped to its most, nothing below 0.
    let packing = "cbuffer C : register(b0, space0) { float3 packed; uint pad0; uint pad1; uint pad2; uint pad3; uint pad4; };\n\
         ByteAddressBuffer table_lists : register(t252, space1);\n\
         ByteAddressBuffer view_shifts : register(t253, space1);\n\
         ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }\n\
         Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }\n\
         RWByteAddressBuffer o : register(u0, space0);\n\
         #include \"tr1fill.hlsli\"\n\
         [numthreads(1, 1, 1)] void main() { o.Store(0, nort_pack(packed)); }\n";
    let pack = rig.pso(&dxc(packing, false).0);
    let mut packed = |v: [f32; 3]| {
        rig.run(&pack, [v[0].to_bits(), v[1].to_bits(), v[2].to_bits(), 0, 0, 0, 0, 0], [1, 1, 1], 1);
        decode(word(rig.out.1, 0))
    };
    assert_eq!(packed([1.0, 0.5, 0.25]), [1.0, 0.5, 0.25]);
    assert_eq!(packed([1.0e6, 0.0, 0.0]), [65408.0, 0.0, 0.0]);
    assert_eq!(packed([-1.0, 2.0, 0.0]), [0.0, 2.0, 0.0]);
    assert_eq!(packed([0.0; 3]), [0.0; 3]);
    // glass71: a miss's distance by the pane's view depth: the pane's place from 1 m, the title's 10000 nearer (the
    // phone, held) and without a depth.
    let miss = packing.replace("o.Store(0, nort_pack(packed));", "o.Store(0, nort_miss_t(packed.x));");
    let miss = rig.pso(&dxc(&miss, false).0);
    for (z, t) in [(2.0f32, 0u32), (1.0, 0), (0.4, 10000.0f32.to_bits()), (-1.0, 10000.0f32.to_bits()), (f32::NAN, 10000.0f32.to_bits())] {
        rig.run(&miss, [z.to_bits(), 0, 0, 0, 0, 0, 0, 0], [1, 1, 1], 1);
        assert_eq!(word(rig.out.1, 0), t, "{z}");
    }
    // glass73: a lit store (t.x a channel) below a quarter of this frame's light about the pixel takes that light;
    // (96, 32)'s is ring 8's (2 and 4) x 3, 9: 2 is below 2.25, 2.5 is not; with no light about the pixel the store
    // stays. glass76: of 2 samples or more: (32, 32)'s one sample (3, 6, 9) alone leaves 1 (glass73 took it: a speck
    // of 4 times the store's own, seen 2); the firefly ring about (192, 16) is 6, not glass73's 754.5: 0.5 takes 6, 3
    // stays (glass73 would have stored 754.5: seen 2), 100 is a speck (seen 1; and 3), 200 a speck glass73 left too.
    let floor = source.replace("float3 c;\n", "float3 c = t.xxx;\n");
    let floor = floor.replace(
        "bool ok = nort_fill(table, other, uv, float2(256.0f, 64.0f), flags >> 1u, float2(512.0f, 128.0f), d, 1.0f, 1.0f, 0.0f, t, (flags & 1u) != 0u, c, from);",
        "bool ok = nort_floor(table, other, uv, float2(256.0f, 64.0f), flags >> 1u, float2(512.0f, 128.0f), d, 1.0f, 1.0f, 0.0f, c, from);",
    );
    assert!(floor.contains("float3 c = t.xxx;") && floor.contains("bool ok = nort_floor("), "{floor}");
    let floor = rig.pso(&dxc(&floor, false).0);
    let mut floored = |h: [u32; 2], v: f32| {
        let uv = [((2 * h[0]) as f32 + 0.5) / 512.0, ((2 * h[1]) as f32 + 0.5) / 128.0];
        rig.run(&floor, [table, other, uv[0].to_bits(), uv[1].to_bits(), v.to_bits(), 0, 0.5f32.to_bits(), 4 << 1], [1, 1, 1], 1);
        let w: Vec<u32> = (0..6).map(|k| word(rig.out.1, k)).collect();
        (w[5] == 1, [f32::from_bits(w[1]), f32::from_bits(w[2]), f32::from_bits(w[3])], w[0])
    };
    assert_eq!(floored([96, 32], 2.0), (true, [9.0; 3], 0), "a dark store takes this frame's light");
    assert_eq!(floored([96, 32], 2.5), (false, [2.5; 3], 0), "a quarter's luma or more stays");
    assert_eq!(floored([160, 32], 0.1), (false, [0.1; 3], 0), "no light about it: the store stays");
    assert_eq!(floored([32, 32], 1.0), (false, [1.0; 3], 2), "one sample alone is no neighbourhood");
    assert_eq!(floored([192, 16], 0.5), (true, [6.0; 3], 2), "the firefly left out");
    assert_eq!(floored([192, 16], 3.0), (false, [3.0; 3], 2), "glass73 would have stored 754.5");
    // glass-check76: the title's own speck (over 4 x 6 and over every sample but the brightest, 2 x 3) is scaled down to
    // that sample's 6; about (192, 48) (six of 2, two of 1000: the light 506 / 7 x 3 = 433.7, the second brightest 3000)
    // a store of 2000 is a highlight of two samples and stays, 5000 is over both and takes 3000. Before glass-check76
    // 100 and 200 stayed (a speck stored, only counted) and 5000 too.
    let near = |a: [f32; 3], b: f32| a.iter().all(|v| (v - b).abs() <= 1e-5 * b);
    let (ok, c, seen) = floored([192, 16], 100.0);
    assert!(!ok && near(c, 6.0) && seen == 3, "{c:?} {seen}: a speck of the title's, clamped");
    let (ok, c, seen) = floored([192, 16], 200.0);
    assert!(!ok && near(c, 6.0) && seen == 1, "{c:?} {seen}: a speck glass73 left, clamped");
    assert_eq!(floored([192, 48], 2000.0), (false, [2000.0; 3], 0), "a highlight of two samples stays");
    let (ok, c, seen) = floored([192, 48], 5000.0);
    assert!(!ok && near(c, 3000.0) && seen == 1, "{c:?} {seen}: over the highlight too: its level");
    // glass77: a lit store without history that is a speck (over 4 times this frame's light of the pane about it of 2
    // samples or more and over every sample of it but the brightest) takes that light: ring 8's 9 about (96, 32), its
    // top 12. glass-check77: only a speck; 30 (below 36), a darker store, a highlight of two samples (2000 against the
    // 433.7 and top 3000 about (192, 48)) stay for the floor (glass77 took 9, 6 and 433.7: fails before); 5000 is over
    // both and takes 433.7. With one sample ((32, 32)) or none it stays.
    let uncovered = source.replace("float3 c;\n", "float3 c = t.xxx;\n").replace(
        "bool ok = nort_fill(table, other, uv, float2(256.0f, 64.0f), flags >> 1u, float2(512.0f, 128.0f), d, 1.0f, 1.0f, 0.0f, t, (flags & 1u) != 0u, c, from);",
        "from = 7u; bool ok = nort_uncovered(table, other, uv, float2(256.0f, 64.0f), flags >> 1u, float2(512.0f, 128.0f), d, 1.0f, 1.0f, 0.0f, c);",
    );
    assert!(uncovered.contains("bool ok = nort_uncovered("), "{uncovered}");
    let uncovered = rig.pso(&dxc(&uncovered, false).0);
    let mut taken = |h: [u32; 2], v: f32| {
        let uv = [((2 * h[0]) as f32 + 0.5) / 512.0, ((2 * h[1]) as f32 + 0.5) / 128.0];
        rig.run(&uncovered, [table, other, uv[0].to_bits(), uv[1].to_bits(), v.to_bits(), 0, 0.5f32.to_bits(), 4 << 1], [1, 1, 1], 1);
        let w: Vec<u32> = (0..6).map(|k| word(rig.out.1, k)).collect();
        assert_eq!(w[0], 7);
        (w[5] == 1, [f32::from_bits(w[1]), f32::from_bits(w[2]), f32::from_bits(w[3])])
    };
    assert_eq!(taken([96, 32], 1000.0), (true, [9.0; 3]), "not its lone bright sample");
    assert_eq!(taken([96, 32], 40.0), (true, [9.0; 3]), "over 4 times 9 and over 12");
    assert_eq!(taken([96, 32], 30.0), (false, [30.0; 3]), "below 4 times: the floor's");
    assert_eq!(taken([64, 48], 0.5), (false, [0.5; 3]), "darker: the floor's");
    assert_eq!(taken([192, 48], 2000.0), (false, [2000.0; 3]), "a highlight of two samples stays");
    let (ok, c) = taken([192, 48], 5000.0);
    assert!(ok && near(c, 506.0 / 7.0 * 6.0), "{c:?}: over the highlight too: the pane's light");
    assert_eq!(taken([32, 32], 1000.0), (false, [1000.0; 3]), "one sample about it: the store stays");
    assert_eq!(taken([160, 32], 2.0), (false, [2.0; 3]), "none about it");

    // The file: the fill at the title's three black stores, the gathered samples looked at, its counters at 0x1000.
    let code = std::fs::read_to_string(set().join("34992f2b65a789a5.compute.hlsl")).expect("the file");
    assert_eq!(code.matches("#include \"tr1fill.hlsli\"").count(), 1);
    assert_eq!(code.matches("[WaveSize(32)]\n[numthreads(64, 1, 1)]").count(), 1);
    let call = "nort_filled = nort_fill(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), _691, \
                _713, _748, _821, _327, float2(_4711, _4715), !((abs(_4667) > 1.0f) || (abs(_4663) > 1.0f)), nort_c, nort_from);";
    assert_eq!(code.matches(call).count(), 3);
    // glass73: the floor at the title's two lit stores, by the title's half size. glass76: both weigh the samples by the
    // filter's own _327; the floor says what it saw (a speck stored). glass77: before it, a pixel the title found no
    // history for (_6284 not below 1) and is a speck takes the pane's light about it (nort_uncovered), and the floor is
    // not asked (glass-check77: any other store without history is the floor's, and counted, nort_fresh).
    assert_eq!(code.matches("nort_fresh = !(1.0f > asfloat(_6284));").count(), 2);
    let uncovered = "nort_uncov = nort_fresh && nort_uncovered(_65, _93, float2(_1113, _1114), float2(_129, _130), \
                     nort_table_slot(_93, 3744u), _691, _713, _748, _821, _327, nort_c);";
    assert_eq!(code.matches(uncovered).count(), 2);
    let floor = "nort_dim = !nort_uncov && nort_floor(_65, _93, float2(_1113, _1114), float2(_129, _130), nort_table_slot(_93, 3744u), \
                 _691, _713, _748, _821, _327, nort_c, nort_seen);";
    assert_eq!(code.matches(floor).count(), 2);
    assert_eq!(code.matches("uint nort_seen = 0u;").count(), 2);
    assert_eq!(code.matches("float _327 = ((_237 == 0.0f) || (_253 == 0.0f)) ? 0.0f : _323;").count(), 1);
    assert_eq!(code.matches("nort_speck = (nort_seen & 1u) != 0u;").count(), 2);
    assert!(!code.contains("nort_spiked"), "glass77: its word is 06bb's pane_edge");
    // glass-check76: the packed store takes the clamped speck too (nort_v takes nort_c whatever it is); glass77: the
    // uncovered pixel's light too.
    assert_eq!(code.matches("nort_w = (nort_uncov || nort_dim || nort_speck) ? nort_pack(nort_c) : nort_w;").count(), 1);
    assert_eq!(code.matches("nort_v = float4(nort_c, 0.0f);").count(), 1);
    assert!(!code.contains("nort_size_differs(") && !code.contains("nort_nohist"), "glass76: their places counted the specks");
    assert!(!code.contains("nort_moved"), "glass77: the fills are not split by kind");
    assert!(!code.contains("nort_fill_at"), "the history at the pixel's own place is gone");
    // glass71: the four distances' miss is nort_miss_t's.
    assert_eq!(code.matches(": nort_miss_t(asfloat(_1108))) : 1176256512u;").count(), 4);
    assert!(!code.contains("&& _1197) ? _1199 : 1176256512u;"), "the title's 10000 for every miss is gone");
    assert!(!code.contains("nort_samples("), "glass73: the samples' sums gave their places");
    // A dark store is a black one or a dim one taken up; an uncovered speck's light taken is counted apart, and of the lit
    // stores those without history (glass-check77).
    assert_eq!(code.matches("nort_uncov ? 1u : 0u").count(), 1);
    assert_eq!(code.matches("nort_fresh ? 1u : 0u").count(), 1);
    assert_eq!(code.matches("(nort_before || nort_dim) ? 1u : 0u").count(), 1);
    let text = std::fs::read_to_string(set().join("34992f2b65a789a5.compute.inputs")).expect("the file");
    let d = inputs(&text).expect("it reads");
    assert!(d.as_translation && d.inputs.is_empty());
    let c = d.counts.expect("counts");
    assert_eq!(
        (c.bytes(), c.names.join(" ").as_str(), c.checks.len()),
        (
            0x1000..0x1040,
            "tr1_pixels tr1_dark_before tr1_zero_out_before tr1_zero_out_after tr1_no_history tr1_specks pane_own \
             tr1_uncovered",
            6
        )
    );
    assert_eq!(super::check_text(&c, &c.checks[3]), "tr1_no_history + tr1_zero_out_before <= tr1_pixels");
    assert_eq!(super::check_text(&c, &c.checks[4]), "tr1_uncovered + tr1_specks + tr1_dark_before <= tr1_pixels");
    assert_eq!(super::check_text(&c, &c.checks[5]), "tr1_uncovered <= tr1_no_history");
    // Within a wave's adds, each check's right side before its left (the copy back may land between two): the pixels,
    // the dark stores, the black ones, then what came of them; the rest of the pixels' parts after the pixels.
    let add = |at: u32| code.find(&format!("nort_counts.InterlockedAdd64({at:#x}u,")).unwrap_or_else(|| panic!("adds at {at:#x}"));
    let (pixels, dark, before) = (add(0x1000), add(0x1008), add(0x1010));
    assert!(pixels < dark && dark < before);
    for left in [0x1018, 0x1020, 0x1028, 0x1038] {
        assert!(before < add(left), "{left:#x}");
    }
    // glass-check77: the stores without history (0x1020) before the specks of them taken (0x1038).
    assert!(add(0x1020) < add(0x1038));
    // glass77: 0x1030 is 06bb's (gi.hlsli gi_count_at, its panes' samples beside a nearer surface), not this pass's.
    assert!(!code.contains("InterlockedAdd64(0x1030u"));
    let o6bb = std::fs::read_to_string(set().join("06bb6e728c7c99bf.compute.hlsl")).expect("the file");
    assert_eq!(o6bb.matches("gi_count_at(0x1030u, gi_l, 1u);").count(), 1);
    // fx78: glass77's gi_front branch is gone (gi_front is never a pane). Round 78, bit 1: a pane by its own pixel and no
    // pixel of the 3 x 3 holding its depth (gi_pane_own_depth); only the panes the 3 x 3 did not find go unmarched
    // (water and windows keep their screen reflections); the refused ones (a silhouette) are judged by the 3 x 3.
    assert!(o6bb.contains("gi_l[0] = gi_pane_own ? 1ull : 0ull;") && !o6bb.contains("gi_pane_edge"));
    assert_eq!(o6bb.matches("gi_pane = gi_pane_own_depth(gi_ctx, float3(_792, _797, _800), gi_pane_refused);").count(), 1);
    assert_eq!(o6bb.matches("bool gi_over = gi_over_wide || gi_pane;").count(), 1);
    assert_eq!(o6bb.matches("bool gi_pane_own = gi_pane && !gi_over_wide;").count(), 1);
    assert_eq!(o6bb.matches("(gi_front || gi_pane_own) ? 0.0f : (0.05f + 0.004f * _564)").count(), 1);
    assert!(!o6bb.contains("gi_over_own_depth("), "the own pixel alone is no pane test (silhouettes)");
}

/// lightmix.hlsli's frame in the counters' buffer: the camera's word (roommap.hlsli), the slot of room [`LM_ROOM`] holding
/// room `number` with `cells` cells and 0.5 a channel (roomcells.hlsli RC_ROOM_AT, halves), the view's rooms' mean
/// `view` a channel (gi.hlsli GI_ROOM_AT), the outside's light of the cells' two turns (RC_HEAD_AT + 8 and + 16; the
/// mixer reads it no more since phone67: set, to show the lift does not follow it) and the hold word (RC_HOLD_AT,
/// likewise); the light mixer's sums (0x1040..0x1080) zeroed. [`lm_frame`] also clears the kept lift
/// (lightmix.hlsli LM_KEPT_AT, phone66: nothing kept) and sets the frame (LM_CLOCK_AT) to 1; [`lm_world`] leaves both.
const LM_ROOM: u32 = 37;
/// lightmix.hlsli LM_CLOCK_AT: the frame, group 0's room slot's last word (roomcells.hlsli RC_ROOM_AT + 12).
const LM_CLOCK: u32 = 0xe00 + 12;
/// lightmix.hlsli LM_KEPT_AT: the kept lift and its word (frame | frames without a lift of their own << 16 | faded << 24).
const LM_KEPT: u32 = 0x11b8;

fn lm_world(rig: &mut Rig, camera: u32, number: u32, cells: u32, view: f32, sky: [f32; 2], hold: u32) {
    let half = 0x3800; // 0.5
    rig.set_counts(CAMERA, &[camera]);
    rig.set_counts(0xe00 + 16 * (LM_ROOM & 31), &[number | (cells << 13) | (3 << 24), half | (half << 16), half | (0x4000 << 16), 0]);
    rig.set_counts(0x1e0, &[view.to_bits(); 3]);
    rig.set_counts(0x1180 + 8, &[sky[0].to_bits()]);
    rig.set_counts(0x1180 + 16, &[sky[1].to_bits()]);
    rig.set_counts(0x11b4, &[hold]);
    rig.set_counts(0x1040, &[0; 16]);
}

fn lm_frame(rig: &mut Rig, camera: u32, number: u32, cells: u32, view: f32, sky: [f32; 2], hold: u32) {
    lm_world(rig, camera, number, cells, view, sky, hold);
    rig.set_counts(LM_KEPT, &[0, 0]);
    rig.set_counts(LM_CLOCK, &[1]);
}

/// The day's share by the outside's light (roomcells.hlsli rc_day_share).
fn lm_day(sky: f32) -> f32 {
    let x = (0.04 * sky / 0.5f32).min(1.0e4).powi(4);
    x / (1.0 + x)
}

/// LightMixOutputCS_Scene_Emitters 6a62009bc6a4146e without ray tracing (`docs/topics/ray-tracing-off.md` "Indoors",
/// the emitters; phone65): an adaptive emitter's ambient luma L becomes, with the camera in a room, max(L, K x the
/// room's luma) (lightmix.hlsli `nort_lm_ambient`): the room's light the camera's room's (its slot in the cells' rooms,
/// once it has RC_FEW cells), else the view's rooms' mean; K pi on the SH's branch, 1 on the cache's. Never less than L
/// (a NaN stays). A camera's jump (bit 1 of the hold word) changes nothing (phone66). phone67 (the user: at 19:00
/// indoors with lamps on the phone went back to the title's dim value): at any hour, the outside's light (noon's,
/// 19:00's, one or none known) changes nothing; the room's light by night is its lamps'. With nothing kept the title's
/// L, bit for bit: outdoors, the camera's room not known, without the room's light (an unlit room), and without
/// LARP_COUNTS; a dark room gives its own light, no more.
/// phone66 (c3nort65play: the phone flickered black, frames without their own lift): the lift is kept. A frame without
/// its own (the camera's room not known, no room light) takes the kept lift at full for 120 frames, then it fades over
/// 60; known outdoors, by day or night, it fades over 60 at once; at night in a room the frame has its own; a second
/// dispatch of a frame is as the first; the frame's 16 bits wrap.
/// phone71 (lightmix.hlsli `nort_lm_backlit`): the phone held shows at night as at noon (weight x 2^EV within 5 %), in
/// a room and outdoors; a screen far off in a room too, outdoors by the kept lift's share; else the weight given.
#[test]
fn an_emitter_s_light_is_the_room_s_at_any_hour() {
    let source = "#include \"lightmix.hlsli\"\n\
         cbuffer C : register(b0, space0) { uint l; uint cache; uint x0; uint x1; uint x2; uint x3; uint x4; uint x5; };\n\
         RWByteAddressBuffer o : register(u0, space0);\n\
         [numthreads(32, 1, 1)] void main(uint3 t : SV_GroupThreadID) {\n\
           nort_lm_frame(true);\n\
           float a = nort_lm_ambient(asfloat(l), cache != 0u);\n\
           if (t.x == 0u) { o.Store3(0, uint3(asuint(a), nort_lm_on ? 1u : 0u, asuint(nort_lm_room))); }\n\
           float4 row = float4(50.0f, 0.36754447f, 0.0002f, 2.2f);\n\
           float b = nort_lm_backlit(asfloat(x0), asfloat(x1), 1.0f / 2200.0f, row, float3(0.0f, 0.0f, asfloat(x2)), cache != 0u);\n\
           if (t.x == 0u) { o.Store(20, asuint(b)); }\n\
         #ifdef LARP_COUNTS\n\
           if (t.x == 0u) { o.Store2(12, gi_counts.Load2(LM_KEPT_AT)); }\n\
         #endif\n\
         }\n";
    let mut rig = Rig::new();
    let (with, without) = (rig.pso(&dxc(source, true).0), rig.pso(&dxc(source, false).0));
    // phone71: the backlit rule's weight for weight w at exposure e, `away` metres off (the title's constants).
    let lit = |rig: &mut Rig, pso: &ID3D12PipelineState, w: f32, e: f32, away: f32| {
        rig.run(pso, [0, 1, w.to_bits(), e.to_bits(), away.to_bits(), 0, 0, 0], [1, 1, 1], 1);
        f32::from_bits(word(rig.out.1, 5))
    };
    let at = |rig: &mut Rig, pso: &ID3D12PipelineState, l: f32, cache: bool| {
        rig.run(pso, [l.to_bits(), u32::from(cache), 0, 0, 0, 0, 0, 0], [1, 1, 1], 1);
        (f32::from_bits(word(rig.out.1, 0)), word(rig.out.1, 1) == 1)
    };
    // The kept lift and its word as the dispatch left them.
    let kept = |rig: &Rig| (f32::from_bits(word(rig.out.1, 3)), word(rig.out.1, 4));
    // The camera's room's light, three halves (lm_world's is 0.5 a channel).
    let slot_light = |rig: &mut Rig, half: u32| rig.set_counts(0xe00 + 16 * (LM_ROOM & 31) + 4, &[half | (half << 16), half]);
    let (inside, outside, pi) = (0xc000_0000 | LM_ROOM, 0x8000_0000 | LM_ROOM, std::f32::consts::PI);
    // Noon's outside light, and 19:00's (c3nort65play: 0.025-0.18; a day's share below 0.01).
    let (noon, night) = ([1000.0f32, 1000.0], [2.0f32, 2.0]);
    assert!(lm_day(2.0) < 0.01 && lm_day(1000.0) > 0.99);
    // In the camera's own room (12 cells, 0.5 a channel), at noon, at night, with one, none or no number of the outside's
    // light known: pi x its luma on the SH's branch, its luma on the cache's; never less than the title's own; a NaN stays.
    for sky in [noon, night, [20.0, 0.0], [0.0, 0.0], [f32::NAN, f32::INFINITY]] {
        lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, sky, 0);
        for (l, cache, want) in [(0.0, false, pi * 0.5), (0.0, true, 0.5), (0.1, true, 0.5), (10.0, false, 10.0), (2.0, true, 2.0)] {
            let (a, on) = at(&mut rig, &with, l, cache);
            assert!(on && near(a, want, 1e-5), "{sky:?} {l} {cache}: {a} against {want}");
        }
        assert!(at(&mut rig, &with, f32::NAN, false).0.is_nan(), "{sky:?}: the title's NaN stays");
    }
    // A quick turn (bit 0) and a far jump (bit 1) raise alike; the lift is kept with the frame.
    for hold in [1, 3] {
        lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, hold);
        let (a, on) = at(&mut rig, &with, 0.0, true);
        assert!(on && near(a, 0.5, 1e-5), "hold {hold}: {a}");
        let (lift, w) = kept(&rig);
        assert!(near(lift, 0.5, 1e-5) && w == 1, "hold {hold}: kept {lift} {w:#x}");
    }
    // At night an unlit room (no light in its slot, none in the view's mean), nothing kept: the title's. A dark room
    // (1e-4 a channel): that, no more.
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.0, night, 0);
    slot_light(&mut rig, 0);
    assert_eq!(at(&mut rig, &with, 0.0, false), (0.0, false), "night, an unlit room");
    slot_light(&mut rig, 0x068e);
    let (a, on) = at(&mut rig, &with, 0.0, true);
    assert!(on && near(a, 1.0002e-4, 1e-3), "night, a dark room: {a}");
    // Fewer than RC_FEW cells, another room in the slot, a doorway's mark: the view's rooms' mean (0.25), by day and night.
    for sky in [noon, night] {
        for (camera, number, cells) in [(inside, LM_ROOM, 5), (inside, LM_ROOM + 32, 12), (0xc000_0000 | 8190, LM_ROOM, 12)] {
            lm_frame(&mut rig, camera, number, cells, 0.25, sky, 0);
            let (a, on) = at(&mut rig, &with, 0.0, true);
            assert!(on && near(a, 0.25, 1e-5), "{sky:?} {camera:#x} {number} {cells}: {a}");
        }
    }
    // ... and where that is none (negative, 0), with nothing kept: the title's.
    for view in [-1.0, 0.0] {
        lm_frame(&mut rig, inside, LM_ROOM, 5, view, noon, 0);
        assert_eq!(at(&mut rig, &with, 0.0, true), (0.0, false), "a view's mean of {view}");
    }
    // Outdoors, by day and at night, or the camera's room not known (and no share of pixels in a room), with nothing
    // kept: the title's.
    for (camera, sky) in [(outside, noon), (outside, night), (0, noon)] {
        lm_frame(&mut rig, camera, LM_ROOM, 12, 0.25, sky, 0);
        assert_eq!(at(&mut rig, &with, 0.0, false), (0.0, false), "{camera:#x} {sky:?}");
    }
    // Without LARP_COUNTS (larp binds no counters' buffer then): the title's.
    for sky in [noon, night] {
        lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, sky, 0);
        assert_eq!(at(&mut rig, &without, 0.0, false), (0.0, false), "{sky:?}");
    }

    // phone66: the kept lift. A frame of its own at frame 10, then one frame each without: the camera's room not known,
    // no room light (fewer than RC_FEW cells, no view's mean).
    let lift = 0.5;
    let close = |a: f32, b: f32| if b == 0.0 { a.to_bits() == 0 } else { near(a, b, 1e-5) };
    let frame = |rig: &mut Rig, n: u32, camera: u32, cells: u32, view: f32, sky: [f32; 2], hold: u32| {
        lm_world(rig, camera, LM_ROOM, cells, view, sky, hold);
        rig.set_counts(LM_CLOCK, &[n]);
    };
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 0);
    frame(&mut rig, 10, inside, 12, 0.25, noon, 0);
    let (a, on) = at(&mut rig, &with, 0.0, true);
    assert!(on && near(a, lift, 1e-5), "its own: {a}");
    let gaps = [(0, 12, 0.25, noon), (inside, 5, -1.0, night)];
    for (k, (camera, cells, view, sky)) in gaps.into_iter().enumerate() {
        frame(&mut rig, 11 + k as u32, camera, cells, view, sky, 0);
        let (a, on) = at(&mut rig, &with, 0.0, true);
        assert!(on && near(a, lift, 1e-5), "gap {k}: {a} against the kept {lift}");
        // Another dispatch of the same frame: the same.
        let (b, on) = at(&mut rig, &with, 0.0, true);
        assert!(on && (a.to_bits() == b.to_bits()), "gap {k}, again: {b}");
        let (l, w) = kept(&rig);
        assert!(near(l, lift, 1e-5) && (w == ((11 + k as u32) | ((k as u32 + 1) << 16))), "gap {k}: kept {l} {w:#x}");
    }
    // phone67: no outside light known, or night, in a room with light: the frame's own, the room's now (0.25 a channel at
    // night: the lamps'), not the kept one.
    for (n, sky, half, want) in [(13, [0.0, 0.0], 0x3800, 0.5), (14, night, 0x3400, 0.25)] {
        frame(&mut rig, n, inside, 12, 0.25, sky, 0);
        slot_light(&mut rig, half);
        let (a, on) = at(&mut rig, &with, 0.0, true);
        let (l, w) = kept(&rig);
        assert!(on && near(a, want, 1e-5) && near(l, want, 1e-5) && w == n, "{sky:?}: {a}, kept {l} {w:#x}");
    }
    frame(&mut rig, 15, inside, 12, 0.25, noon, 3);
    let (a, on) = at(&mut rig, &with, 0.0, true);
    assert!(on && near(a, lift, 1e-5) && kept(&rig).1 == 15, "a far jump: {a}");
    // Without its own: at full for 120 frames, then half way at 150, then the title's at 180.
    for (n, share) in [(135, 1.0), (165, 0.5), (195, 0.0)] {
        frame(&mut rig, n, inside, 5, -1.0, night, 0);
        let (a, on) = at(&mut rig, &with, 0.0, true);
        assert!(on == (share > 0.0) && close(a, lift * share), "frame {n}: {a} against {}", lift * share);
    }
    assert_eq!(kept(&rig).0, 0.0, "faded: nothing kept");
    // Known outdoors, by day and at night: it fades at once, over 60 frames; back in a room, at once its own. At night in
    // the room (lamps): its own all along.
    for (camera, sky, fades) in [(outside, noon, true), (outside, night, true), (inside, night, false)] {
        frame(&mut rig, 300, inside, 12, 0.25, noon, 0);
        assert!(near(at(&mut rig, &with, 0.0, true).0, lift, 1e-5));
        for (n, share) in [(315, 0.75), (330, 0.5), (360, 0.0), (361, 0.0)] {
            frame(&mut rig, n, camera, 12, 0.25, sky, 0);
            let share = if fades { share } else { 1.0 };
            let (a, on) = at(&mut rig, &with, 0.0, true);
            assert!(on == (share > 0.0) && close(a, lift * share), "{camera:#x} {sky:?} {n}: {a}");
        }
        frame(&mut rig, 362, inside, 12, 0.25, noon, 0);
        let (a, on) = at(&mut rig, &with, 0.0, true);
        assert!(on && near(a, lift, 1e-5), "back in: {a}");
    }
    // The frame's 16 bits wrap: 32 frames on, at full.
    frame(&mut rig, 0xfff0, inside, 12, 0.25, noon, 0);
    at(&mut rig, &with, 0.0, true);
    frame(&mut rig, 0x1_0010, inside, 5, -1.0, noon, 0);
    let (a, on) = at(&mut rig, &with, 0.0, true);
    assert!(on && near(a, lift, 1e-5) && (kept(&rig).1 == (0x10 | (32 << 16))), "wrapped: {a} {:#x}", kept(&rig).1);

    // phone71: a screen is backlit. The phone 1 m off at noon in the room (EV -7.335) and at night (EV -0.66), from the
    // floor: weight x 2^EV the same within 5 %, in the room and outdoors with nothing kept. Without LARP_COUNTS, and a
    // sign 100 m off outdoors with nothing kept: the weight given, bit for bit; a NaN stays; a weight above the rule's
    // stays. Known outdoors as the kept lift fades (half way, 30 frames on): a screen off by that share of the rule's.
    let (floor, ev) = (0.0002f32, |v: f32| 2.0f32.powf(v));
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 0);
    let day = lit(&mut rig, &with, floor, ev(-7.335), 1.0) * ev(-7.335);
    assert!(day > 50.0 * floor * ev(-7.335), "noon: {day}");
    for camera in [inside, outside] {
        lm_frame(&mut rig, camera, LM_ROOM, 12, 0.25, night, 0);
        let shown = lit(&mut rig, &with, floor, ev(-0.66), 1.0) * ev(-0.66);
        assert!(near(shown, day, 0.05), "{camera:#x}: {shown} against noon's {day}");
        assert_eq!(lit(&mut rig, &without, floor, ev(-0.66), 1.0).to_bits(), floor.to_bits(), "{camera:#x}: without");
        assert!(lit(&mut rig, &with, f32::NAN, ev(-0.66), 1.0).is_nan(), "{camera:#x}: a NaN");
        assert_eq!(lit(&mut rig, &with, 1.0, ev(-0.66), 1.0), 1.0, "{camera:#x}: above");
    }
    let sign = lit(&mut rig, &with, floor, ev(-0.66), 100.0);
    assert_eq!(sign.to_bits(), floor.to_bits(), "a sign outdoors");
    frame(&mut rig, 400, inside, 12, 0.25, night, 0);
    let full = lit(&mut rig, &with, floor, ev(-0.66), 100.0);
    assert!(near(full * ev(-0.66), day, 0.05), "a TV: {full}");
    frame(&mut rig, 430, outside, 12, 0.25, night, 0);
    let half = lit(&mut rig, &with, floor, ev(-0.66), 100.0);
    assert!(near(half, 0.5 * full, 1e-4), "fading: {half} against {full}");
}

/// LightMixOutputCS_Scene_Emitters 6a62009bc6a4146e (phone65): an adaptive emitter's weight is max(floor, most x
/// t(L)), t the title's curve of L / (1 + L x exposure) (t(0) = 0); the phone indoors without rays sat at the floor
/// (0.0002 against 2.2). The curve the counters run again (lightmix.hlsli `nort_lm_weight`) is the title's, as the
/// file has it. By day in a room an emitter of no light of its own leaves the floor (on the SH's branch 100 times it
/// and more, at the captures' first constants row, exposure 1 and 1 / 100 as the second row's x), on a far jump too;
/// phone67: at night in a room lit by lamps as much; in an unlit room at night, and outdoors by day and at night, with
/// nothing kept, its weight is the title's, bit for bit, and in a dark room the floor. phone66: a frame without its own
/// lift stays off the floor by the kept one, by day and at night, and fades to the floor outdoors, by day and at night.
/// phone71 (the user: the phone at 00:00 by lamps dimmer than at 12:00; "it has its own backlight"): the picture shows
/// weight x 2^EV, and a screen within 3 m of the camera (anywhere) or any in a room (lit or not; TVs) takes at least
/// noon's indoor weight on its branch x noon's exposure / the frame's: at night, held, by lamps or outdoors, and in a
/// room, the screen's weight x exposure is noon's within 5 % (on the SH's branch its own noon's), at the title's constants (the second row's x 2200, the light
/// sensor's irradiance threshold in visualsettings.dat); in sunlight brighter than noon's room at most the title's
/// most; a sign far off outdoors keeps the title's. The counters say so: the records, the adaptive ones, those near
/// the camera, raised, at the floor before and after (the final weight), raised by the kept lift, raised by the
/// backlit rule. The file calls the mixer at both lists' luma and the backlit rule at both lists' weight with the
/// emitter's camera-relative place, its first group keeps the lift, it adds its counters' right sides first, the kept
/// lift lies in the cells' head where nothing else is, and without LARP_COUNTS it keeps nothing of it.
#[test]
fn the_light_mixer_s_floor_lifts_only_in_a_room() {
    let code = std::fs::read_to_string(set().join("6a62009bc6a4146e.compute.hlsl")).expect("the file");
    let (from, to) = ("                    precise float _4218 = ", "                    precise float _4303 = ");
    // The title's curve: the file's span, the backlit rule (phone71) taken off its weight.
    let (call, args) = ("nort_lm_backlit(", ", _4196, _4177, _4211, float3(_2843, _2846, _2849), _2889)");
    let span = &code[code.find(from).expect("the curve")..code.find(to).expect("after it")];
    assert_eq!((span.matches(call).count(), span.matches(args).count()), (1, 1));
    let title = span.replace(args, ")").replace(call, "(");
    let source = format!(
        "#include \"lightmix.hlsli\"\n\
         cbuffer C : register(b0, space0) {{ uint op; uint l; uint cache; uint e; uint inv; uint n; uint x0; uint x1; }};\n\
         RWByteAddressBuffer o : register(u0, space0);\n\
         static const float4 lm_row = float4(50.0f, 0.36754447f, 0.0002f, 2.2f);\n\
         float title_weight(float _4176, float _4196, float _4177, float4 _4211) {{\n\
           float _4178 = 0.999999940395355224609375f * _4176;\n\
           bool _4179 = _4176 == 0.0f;\n\
           float _4212 = _4211.x;\n\
           float _4213 = _4211.y;\n\
           float _4214 = _4211.z;\n\
           uint _4215 = asuint(_4214);\n\
           float _4216 = _4211.w;\n\
           uint _4167 = 0u;\n\
           uint _2798 = asuint(1.0f);\n\
           float _425 = 1.0f;\n\
         {title}\
           return _4302;\n\
         }}\n\
         [numthreads(32, 1, 1)] void main(uint3 t : SV_GroupThreadID) {{\n\
           float ex = asfloat(e);\n\
           float iv = asfloat(inv);\n\
           if (op == 0u) {{\n\
             float lk = (t.x == 0u) ? 0.0f : (exp2(float(t.x) - 16.0f) * asfloat(l));\n\
             o.Store2(8u * t.x, uint2(asuint(title_weight(lk, ex, iv, lm_row)), asuint(nort_lm_weight(lk, ex, iv, lm_row))));\n\
           }}\n\
           if (op == 1u) {{\n\
             nort_lm_frame(true);\n\
             if (t.x < n) {{\n\
               nort_lm_emitter();\n\
               float title = asfloat(l);\n\
               float ours = nort_lm_ambient(title, cache != 0u);\n\
               nort_lm_seen(title, ours, cache != 0u, ex, iv, lm_row);\n\
               float w = title_weight(ours, ex, iv, lm_row);\n\
               float shown = nort_lm_backlit(w, ex, iv, lm_row, float3(0.0f, asfloat(x0), 0.0f), cache != 0u);\n\
               o.Store3(12u * t.x, uint3(asuint(title_weight(title, ex, iv, lm_row)), asuint(shown), asuint(w)));\n\
             }}\n\
             nort_lm_count();\n\
           }}\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let floor = 0.0002f32;
    // The port against the title's code: L from 2^-15 to 2^15 times a scale, and 0.
    let (mut at_floor, mut above) = (0, 0);
    for (scale, e, inv) in [(1.0f32, 0.0f32, 0.01f32), (1.0, 1.0, 0.01), (3.0, 8.0, 0.02), (0.3, 1.0, 0.02)] {
        rig.run(&pso, [0, scale.to_bits(), 0, e.to_bits(), inv.to_bits(), 0, 0, 0], [1, 1, 1], 1);
        for k in 0..32 {
            let (title, ours) = (f32::from_bits(word(rig.out.1, 2 * k)), f32::from_bits(word(rig.out.1, 2 * k + 1)));
            assert!(title >= floor && near(ours, title, 1e-4), "{scale} {e} {inv}, lane {k}: {ours} against the title's {title}");
            if title == floor { at_floor += 1 } else { above += 1 }
        }
    }
    assert!(at_floor >= 8 && above >= 8, "{at_floor} at the floor, {above} above");
    // One adaptive emitter at exposure e, 1 / the second row's x, `away` metres from the camera: its weight by the
    // title's L, our final one (after the backlit rule), ours before that rule, and the sums.
    let seen = |rig: &mut Rig, l: f32, cache: bool, e: f32, inv: f32, away: f32| {
        rig.run(&pso, [1, l.to_bits(), u32::from(cache), e.to_bits(), inv.to_bits(), 1, away.to_bits(), 0], [1, 1, 1], 1);
        let w = |k| f32::from_bits(word(rig.out.1, k));
        let (title, ours, lifted) = (w(0), w(1), w(2));
        let sums = rig.counts();
        (title, ours, lifted, (0..8).map(|k| sums.sum(0x1040 + 8 * k)).collect::<Vec<u64>>())
    };
    // Exposure 1, 1 / 100, a screen 100 m off.
    let one = |rig: &mut Rig, l: f32, cache: bool| {
        let (title, ours, _, sums) = seen(rig, l, cache, 1.0, 0.01, 100.0);
        (title, ours, sums)
    };
    let (inside, noon) = (0xc000_0000 | LM_ROOM, [1000.0, 1000.0]);
    // By day in the room, no light of its own: off the floor, by 100 times and more on the SH's branch.
    for (cache, most) in [(false, 100.0), (true, 50.0)] {
        lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 0);
        let (title, ours, sums) = one(&mut rig, 0.0, cache);
        assert!(title == floor && ours > most * floor, "{cache}: {ours} against {title}");
        assert_eq!(sums, [1u64, 1, 0, 1, 1, 0, 0, 0], "{cache}");
    }
    // Light of its own below the room's: raised, off the floor before already.
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 0);
    let (title, ours, sums) = one(&mut rig, 0.01, true);
    assert!(title > floor && ours > title, "{ours} against {title}");
    assert_eq!(sums, [1u64, 1, 0, 1, 0, 0, 0, 0], "{sums:?}");
    // Light above the room's: the title's, bit for bit.
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 0);
    let (title, ours, sums) = one(&mut rig, 10.0, false);
    assert_eq!(ours.to_bits(), title.to_bits());
    assert_eq!(sums, [1u64, 1, 0, 0, 0, 0, 0, 0], "{sums:?}");
    // A far jump: raised as any frame of its own.
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 2);
    let (title, ours, sums) = one(&mut rig, 0.0, false);
    assert!(title == floor && ours > 100.0 * floor, "a far jump: {ours}");
    assert_eq!(sums, [1u64, 1, 0, 1, 1, 0, 0, 0], "a far jump");
    // phone67: at night (19:00's outside light, a day's share below 0.01) in a room lit by lamps (0.5 a channel): off the
    // floor as by day, by its own lift.
    let (outside, night) = (0x8000_0000 | LM_ROOM, [2.0f32, 2.0]);
    for (cache, most) in [(false, 100.0), (true, 50.0)] {
        lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, night, 0);
        let (title, ours, sums) = one(&mut rig, 0.0, cache);
        assert!(title == floor && ours > most * floor, "night, {cache}: {ours} against {title}");
        assert_eq!(sums, [1u64, 1, 0, 1, 1, 0, 0, 0], "night, {cache}");
    }
    // Outdoors by day and at night, with nothing kept, a screen 100 m off: the floor stays, the title's bit for bit.
    let slot = 0xe00 + 16 * (LM_ROOM & 31) + 4;
    for (camera, sky) in [(outside, noon), (outside, night)] {
        lm_frame(&mut rig, camera, LM_ROOM, 12, 0.25, sky, 0);
        rig.set_counts(slot, &[0x3800 | (0x3800 << 16), 0x3800]);
        let (title, ours, sums) = one(&mut rig, 0.0, false);
        assert_eq!((title, ours.to_bits()), (floor, floor.to_bits()), "{camera:#x} {sky:?}");
        assert_eq!(sums, [1u64, 1, 0, 0, 1, 1, 0, 0], "{camera:#x} {sky:?}");
    }
    // phone71: at night in an unlit room (no light in its slot nor in the view's mean; the title's L) and in a dark one
    // (1e-4 a channel: raised, still the floor by L), a screen is backlit: off the floor by the backlit rule alone.
    for (view, light, raised) in [(0.0, 0, 0u64), (0.0, 0x068e, 1)] {
        lm_frame(&mut rig, inside, LM_ROOM, 12, view, night, 0);
        rig.set_counts(slot, &[light | (light << 16), light]);
        let (title, ours, lifted, sums) = seen(&mut rig, 0.0, false, 1.0, 0.01, 100.0);
        assert!(title == floor && lifted == floor && ours > 30.0 * floor, "{light:#x}: {ours}");
        assert_eq!(sums, [1u64, 1, 0, raised, 1, 0, 0, 1], "{light:#x}");
    }
    // phone66: its own lift at frame 1, then a frame of no room light: off the floor as much, by the kept lift (lm_held);
    // then outdoors, 15 frames on, fading but off the floor (lm_held too); 45 more, the floor, the title's bit for bit. By
    // day and at night alike. The backlit rule (at exposure 1 below the kept lift's weight) raises none of them.
    for sky in [noon, night] {
        lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, sky, 0);
        let (_, own, sums) = one(&mut rig, 0.0, false);
        assert_eq!(sums, [1u64, 1, 0, 1, 1, 0, 0, 0], "{sky:?}: its own");
        for (n, camera, cells, view, want) in [(2, inside, 5, -1.0, [1u64, 1, 0, 1, 1, 0, 1, 0]), (17, outside, 12, 0.25, [1, 1, 0, 1, 1, 0, 1, 0])] {
            lm_world(&mut rig, camera, LM_ROOM, cells, view, sky, 0);
            rig.set_counts(LM_CLOCK, &[n]);
            let (title, ours, sums) = one(&mut rig, 0.0, false);
            assert!(title == floor && ours > 50.0 * floor && ours <= own, "{sky:?} frame {n}: {ours} against its own {own}");
            assert_eq!(sums, want, "{sky:?} frame {n}");
        }
        lm_world(&mut rig, outside, LM_ROOM, 12, 0.25, sky, 0);
        rig.set_counts(LM_CLOCK, &[62]);
        let (title, ours, sums) = one(&mut rig, 0.0, false);
        assert_eq!((title, ours.to_bits()), (floor, floor.to_bits()), "{sky:?}: faded");
        assert_eq!(sums, [1u64, 1, 0, 0, 1, 1, 0, 0], "{sky:?}: faded");
    }

    // phone71: what the picture shows (weight x 2^EV) at the title's constants (1 / 2200). Noon in the room (88 a
    // channel, c3nort70play room 513 at 12:00, EV -7.335), the phone 1 m off: the lift's weight, the backlit rule's own
    // level (it raises nothing), near.
    let (inv, held, far) = (1.0f32 / 2200.0, 1.0f32, 100.0f32);
    let ev = |v: f32| 2.0f32.powf(v);
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 0);
    rig.set_counts(slot, &[0x5580 | (0x5580 << 16), 0x5580]);
    let (title, ours, lifted, sums) = seen(&mut rig, 0.0, true, ev(-7.335), inv, held);
    let shown = ours * ev(-7.335);
    assert!(title == floor && ours > 100.0 * floor && near(ours, lifted, 1e-3), "noon: {ours} against {lifted}");
    assert_eq!(sums, [1u64, 1, 1, 1, 1, 0, 0, 0], "noon");
    // At night by lamps (1 / 64 a channel; room 513 at 00:00: 0.012) at EV -0.66, -1.2 and 0.1, the phone held: shown as
    // at noon within 5 %; by the lift alone at the floor, under half of it. Outdoors at night with nothing kept, held:
    // the same. A screen 100 m off in the room (a TV): the same. In sunlight (EV -12.4): the same; brighter (EV -14):
    // the title's most.
    let lamps = 0x2400;
    for (camera, v, away) in [(inside, -0.66, held), (inside, -1.2, held), (inside, 0.1, held), (outside, -0.66, held), (inside, -0.66, far), (outside, -12.4, held)] {
        lm_frame(&mut rig, camera, LM_ROOM, 12, 0.25, night, 0);
        rig.set_counts(slot, &[lamps | (lamps << 16), lamps]);
        let (title, ours, lifted, sums) = seen(&mut rig, 0.0, true, ev(v), inv, away);
        assert!(title == floor && near(ours * ev(v), shown, 0.05), "{camera:#x} EV {v} {away} m: {} against noon's {shown}", ours * ev(v));
        // c3nort70play's nights (EV -0.66, -1.2): the lift alone at the floor, 0.39 and 0.27 of noon's.
        assert!(lifted * ev(v) < 0.5 * shown || !(-2.0..-0.5).contains(&v), "{camera:#x} EV {v}: the lift alone {lifted}");
        let (near_n, raised) = (u64::from(away < 3.0), u64::from(camera == inside));
        assert_eq!(sums, [1u64, 1, near_n, raised, 1, 0, 0, 1], "{camera:#x} EV {v} {away} m");
    }
    // On the SH's branch the lift is pi x the room's luma, so noon shows brighter (1.32 x by the curve); the backlit rule
    // keeps that branch's noon: held at night by lamps, shown as its own noon within 5 %.
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, noon, 0);
    rig.set_counts(slot, &[0x5580 | (0x5580 << 16), 0x5580]);
    let (_, ours, lifted, sums) = seen(&mut rig, 0.0, false, ev(-7.335), inv, held);
    let shown_sh = ours * ev(-7.335);
    assert!(near(ours, lifted, 1e-3) && shown_sh > 1.2 * shown, "noon, SH: {ours} against {lifted}, {shown_sh} against {shown}");
    assert_eq!(sums, [1u64, 1, 1, 1, 1, 0, 0, 0], "noon, SH");
    lm_frame(&mut rig, inside, LM_ROOM, 12, 0.25, night, 0);
    rig.set_counts(slot, &[lamps | (lamps << 16), lamps]);
    let (_, ours, _, sums) = seen(&mut rig, 0.0, false, ev(-0.66), inv, held);
    assert!(near(ours * ev(-0.66), shown_sh, 0.05), "night, SH: {} against noon's {shown_sh}", ours * ev(-0.66));
    assert_eq!(sums, [1u64, 1, 1, 1, 1, 0, 0, 1], "night, SH");
    lm_frame(&mut rig, outside, LM_ROOM, 12, 0.25, noon, 0);
    let (_, ours, _, _) = seen(&mut rig, 0.0, true, ev(-14.0), inv, held);
    assert_eq!(ours, 2.2, "sunlight: the title's most");
    // A sign 100 m off outdoors at night, nothing kept: the title's, bit for bit.
    lm_frame(&mut rig, outside, LM_ROOM, 12, 0.25, night, 0);
    let (title, ours, _, sums) = seen(&mut rig, 0.0, true, ev(-0.66), inv, far);
    assert_eq!((title, ours.to_bits()), (floor, floor.to_bits()), "a sign");
    assert_eq!(sums, [1u64, 1, 0, 0, 1, 1, 0, 0], "a sign");

    // The file: the mixer at both lists' luma (their cache flags: the record's +68 all ones), each adaptive emitter seen
    // with the title's exposure, 1 / the second row's x and the first row; the frame before, the sums after.
    assert_eq!(code.matches("#include \"lightmix.hlsli\"").count(), 1);
    // At a line's start: the header's comment names the attribute too.
    assert_eq!(code.matches("\n[numthreads(32, 1, 1)]").count(), 1);
    assert_eq!(code.matches("nort_lm_emitter();").count(), 2);
    for line in [
        "bool _2889 = 4294967295u == _2888;",
        "bool _7020 = 4294967295u == _7019;",
        "float _4176 = nort_lm_ambient(nort_l1, _2889);",
        "float _8304 = nort_lm_ambient(nort_l2, _7020);",
        "nort_lm_seen(nort_l1, _4176, _2889, _4196, _4177, _4211);",
        "nort_lm_seen(nort_l2, _8304, _7020, _8322, _8300, _8337);",
        // phone71: the backlit rule at both lists' weight, with the emitter's camera-relative place (the record's +0
        // plus table 1 +256 +192, where each list asks the irradiance cache) and the list's cache flag (its K).
        "float _4302 = nort_lm_backlit((((_4215 | _4295) & 2147483647u) == 0u) ? asfloat(_4215 & _4295) : max(_4214, _4294), _4196, _4177, _4211, float3(_2843, _2846, _2849), _2889);",
        "float _8426 = nort_lm_backlit((((_8341 | _8419) & 2147483647u) == 0u) ? asfloat(_8341 & _8419) : max(_8340, _8418), _8322, _8300, _8337, float3(_6976, _6979, _6981), _7020);",
        "precise float _2843 = _2838.x + _2842;",
        "precise float _6976 = _6971.x + asfloat(_6934);",
        "precise float _4177 = 1.0f / _345.x;",
        "precise float _8300 = 1.0f / _4609.x;",
        "    nort_lm_frame(all(gl_WorkGroupID == 0u));\n    comp_main();\n    nort_lm_count();\n}",
    ] {
        assert_eq!(code.matches(line).count(), 1, "{line}");
    }
    let text = std::fs::read_to_string(set().join("6a62009bc6a4146e.compute.inputs")).expect("the file");
    let d = inputs(&text).expect("it reads");
    assert!(d.as_translation && d.inputs.is_empty());
    let c = d.counts.expect("counts");
    assert_eq!(
        (c.bytes(), c.names.join(" ").as_str(), c.checks.len()),
        (
            0x1040..0x1080,
            "lm_emitters lm_adaptive lm_near lm_raised lm_floor_before lm_floor_after lm_held lm_backlit",
            7
        )
    );
    // Within a wave's adds, each check's right side before its left (the copy back may land between two).
    let mix = std::fs::read_to_string(set().join("lightmix.hlsli")).expect("the file");
    // The view's rooms' mean where gi.hlsli keeps it (lightmix.hlsli copies the figure).
    let gi = std::fs::read_to_string(set().join("gi.hlsli")).expect("the file");
    assert!(gi.contains("#define GI_ROOM_AT 0x1e0u") && mix.contains("#define LM_ROOM_AT 0x1e0u"));
    let add =|at: u32| mix.find(&format!("gi_counts.InterlockedAdd64({at:#x}u,")).unwrap_or_else(|| panic!("adds at {at:#x}"));
    assert!(add(0x1040) < add(0x1048));
    for left in [0x1050, 0x1058, 0x1060] {
        assert!(add(0x1048) < add(left), "{left:#x}");
    }
    assert!(add(0x1060) < add(0x1068));
    for left in [0x1070, 0x1078] {
        assert!(add(0x1058) < add(left), "{left:#x}");
    }
    // The kept lift (phone66) in the rooms' cells' head behind the hold word, before the cells, named by no other file
    // of the set; the frame it is kept by, group 0's room slot's last word, is b48d's bind number.
    let cells = std::fs::read_to_string(set().join("roomcells.hlsli")).expect("the file");
    assert!(cells.contains("#define RC_HOLD_AT 0x11b4u") && cells.contains("#define RC_AT 0x11c0u"));
    assert!(mix.contains("#define LM_KEPT_AT 0x11b8u") && mix.contains("#define LM_CLOCK_AT (RC_ROOM_AT + 12u)"));
    assert!(cells.contains("f32tof16(mean.z) | (f32tof16(f.sky) << 16u), f.n));"));
    for e in std::fs::read_dir(set()).expect("the set").flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == "lightmix.hlsli" || !(name.ends_with(".hlsl") || name.ends_with(".hlsli")) {
            continue;
        }
        let text = std::fs::read_to_string(e.path()).expect("the file");
        assert!(!text.contains("0x11b8u") && !text.contains("0x11bcu") && !text.contains("LM_KEPT_AT +"), "{name}");
    }
    // Without LARP_COUNTS nothing of ours is left: no counters, no wave operation.
    let (_, listing) = file("6a62009bc6a4146e", false);
    assert!(listing.contains("@main") && !listing.contains("atomicBinOp") && !listing.contains("@dx.op.wave"));
    let (_, listing) = file("6a62009bc6a4146e", true);
    assert_eq!(listing.matches("call i64 @dx.op.atomicBinOp.i64").count(), 8);
}

/// lights77 (gi.hlsli gi_thin_bright): a small bright thing (a traffic light's lens at 10 m, 8 x 8 pixels of 64, its
/// light 100 against 1) that a ray passes 1.3 m behind, within the step's sweep, lights nothing: the ray goes on (here
/// it leaves the screen: a miss). A ray that meets the lens within its own thickness keeps its light, and a bright wall
/// (40 m; all above the floor's band 100) met by a far step is kept at the crossing the halvings find.
#[test]
fn a_bright_thing_the_ray_passes_behind_lights_nothing() {
    let source = format!(
        "cbuffer C : register(b0, space0) {{ uint op; uint pad; float ox; float oy; float oz; float ax; float ay; float az; }};\n\
         RWByteAddressBuffer out_words : register(u0, space0);\n\
         {BEFORE_GI}\
         [numthreads(1, 1, 1)] void main() {{\n\
           GiCtx c = (GiCtx)0;\n\
           c.valid = true;\n\
           c.m0 = c.r0 = float3(1.0f, 0.0f, 0.0f);\n\
           c.m1 = c.r1 = float3(0.0f, 1.0f, 0.0f);\n\
           c.m2 = c.r2 = float3(0.0f, 0.0f, 1.0f);\n\
           c.c8 = 1.0f;\n\
           c.dims = float2(64.0f, 64.0f);\n\
           c.dtex = uint2(64u, 64u);\n\
           c.rtex = uint2(32u, 32u);\n\
           c.decode = 1.0f;\n\
           float3 o = float3(ox, oy, oz);\n\
           GiHit h = gi_march(c, o, float3(ax, ay, az) - o, 0.1f, 250.0f, 0.0f);\n\
           out_words.Store3(0, uint3(h.hit ? 1u : 0u, asuint(h.light.x), asuint(h.t)));\n\
         }}\n"
    );
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(&source, true).0);
    let lens = |x: u32, y: u32| (28..36).contains(&x) && (28..36).contains(&y);
    // Device depth 1 / z (c8 1, c12 + 1 0): the lens at 10 m before a wall at 40 m.
    rig.texture_in(DEPTH, [64, 64], false, |x, y| if lens(x, y) { [0.1, 0.0, 0.0, 0.0] } else { [0.025, 0.0, 0.0, 0.0] });
    for k in 1..6 {
        rig.texture_none(INPUTS_AT + k);
    }
    let ask = |rig: &mut Rig, o: [f32; 3], at: [f32; 3]| {
        let v = [o[0], o[1], o[2], at[0], at[1], at[2]].map(f32::to_bits);
        rig.run(&pso, [0, 0, v[0], v[1], v[2], v[3], v[4], v[5]], [1, 1, 1], 1);
        (word(rig.out.1, 0), f32::from_bits(word(rig.out.1, 1)), f32::from_bits(word(rig.out.1, 2)))
    };
    // The lit picture at half the size: the lens 100, else 1.
    rig.texture_in(INPUTS_AT, [32, 32], false, |x, y| if lens(2 * x, 2 * y) { [100.0; 4] } else { [1.0; 4] });
    let road = [0.0, -3.0, 8.0];
    // Behind the lens: its 8th step (3.85 m) lies 1.3 m behind it, within the sweep (1.34 m); the crossing is 0.78 m.
    let (hit, light, _) = ask(&mut rig, road, [0.0, 0.0, 13.0]);
    assert_eq!((hit, light), (0, 0.0), "the ray passed behind the lens");
    // Into it: the same step 0.21 m behind its face, within its own thickness (0.29 m).
    let (hit, light, t) = ask(&mut rig, road, [0.0, 0.0, 10.1]);
    assert_eq!((hit, light), (1, 100.0), "the lens met");
    assert!((t - 3.852).abs() < 0.01, "{t}");
    // A wall 40 m off, bright above the floor's band (rows 40 on, the origin's): a far step 2.5 m behind it (the sweep
    // 10 m) is kept where the halvings cross it, 0.35 m in; not bright (the lens's picture), the step as it was.
    let wall = [-6.0, -3.0, 8.0];
    let at = [-6.0, 34.5, 41.0];
    let (hit, light, t) = ask(&mut rig, wall, at);
    assert_eq!((hit, light), (1, 1.0), "a dim wall");
    assert!((t - 52.28).abs() < 0.05, "{t}");
    rig.texture_in(INPUTS_AT, [32, 32], false, |_, y| if y >= 20 { [1.0; 4] } else { [100.0; 4] });
    let (hit, light, t) = ask(&mut rig, wall, at);
    assert_eq!((hit, light), (1, 100.0), "a bright wall");
    assert!((t - 48.96).abs() < 0.05, "{t}");
    // lights-check77: the wall 12 m off, close behind the lens. The 9th step (6.49 m) lies 1.79 m behind the lens, past its
    // sweep (1.54 m): not taken. The 10th (10.93 m) lies 2.39 m in the bright wall (sweep 2.60 m), which the ray crossed
    // at 6.85 m behind the lens. From a step behind a surface the halvings close on the lens and dropped the wall: kept.
    rig.texture_in(DEPTH, [64, 64], false, |x, y| if lens(x, y) { [0.1, 0.0, 0.0, 0.0] } else { [1.0 / 12.0, 0.0, 0.0, 0.0] });
    let (hit, light, t) = ask(&mut rig, [-4.0, -5.0, 8.0], [-0.5, 1.0, 13.0]);
    assert_eq!((hit, light), (1, 100.0), "a wall behind the lens");
    assert!((t - 10.93).abs() < 0.02, "{t}");
    // Both marches take it: b48d's and 06bb's (after its own far halvings).
    let gi = std::fs::read_to_string(set().join("gi.hlsli")).expect("the file");
    assert_eq!(
        gi.matches("take = take && (!(front_prev || (i == 0u)) || gi_thin_bright(c, origin, qo, dn, tprev, ht, hpx, huv, hzs));").count(),
        1
    );
    for hash in ["b48d48f8304e5bd3", "06bb6e728c7c99bf"] {
        let text = std::fs::read_to_string(set().join(format!("{hash}.compute.hlsl"))).expect("the file");
        assert!(text.contains("#include \"gi.hlsli\"") && text.contains("gi_march("), "{hash}");
    }
}

/// C4SECOND: what the translator's pass `short` takes the card's own conversion and maximum for (`larp-shader`
/// `emit/lower.rs`, `f16_bits` and `max_min`; docs/topics/core3-card.md "A second form of the programs").
#[test]
fn c4second_the_card_s_short_forms() {
    const N: usize = 65536;
    let source = "cbuffer C : register(b0, space0) { uint4 tables; uint4 more; };\n\
         [WaveSize(32)] [numthreads(32, 1, 1)] void main(uint3 t : SV_DispatchThreadID) {\n\
           ByteAddressBuffer v = ResourceDescriptorHeap[3];\n\
           RWByteAddressBuffer o = ResourceDescriptorHeap[4];\n\
           float x = asfloat(v.Load(4 * t.x)), y = asfloat(v.Load(4 * ((t.x + 1) & 65535)));\n\
           precise float rounded = mad(x, 0.000338450772, x);\n\
           o.Store4(16 * t.x, uint4(f32tof16(rounded), f32tof16(x), asuint(max(x, y)), asuint(min(x, y))));\n\
         }\n";
    let widened = |h: u32| -> f64 {
        let (e, m) = (h >> 10 & 31, f64::from(h & 1023));
        let size = if e == 0 { m * 2f64.powi(-24) } else { (1024.0 + m) * 2f64.powi(e as i32 - 25) };
        if h & 0x8000 != 0 { -size } else { size }
    };
    // Both zeros, no number and the infinities; every finite half; then floats from below the least half to the greatest.
    let mut words = vec![0x8000_0000u32, 0, 0x8000_0000, 0x8000_0000, 0x7fc0_0000, 0x7f80_0000, 0xff80_0000, 0x3f80_0000];
    let halves = words.len()..words.len() + 0x7c00;
    words.extend((0..0x7c00).map(|h| (widened(h) as f32).to_bits()));
    let floats = words.len()..N;
    let (from, to) = (0x3300_0000u32, 0x477f_e000u32);
    let step = (to - from) / floats.len() as u32;
    words.extend(floats.clone().enumerate().map(|(k, _)| (from + k as u32 * step) | (k as u32 & 1) << 31));
    let mut rig = Rig::new();
    let pso = rig.pso(&dxc(source, true).0);
    rig.buffer_in(3, true, &words);
    let out = rig.buffer_out(4, true, 4 * N as u32);
    rig.run(&pso, [0; 8], [N as u32 / 32, 1, 1], 1);
    let got = |k: usize| -> [u32; 4] { std::array::from_fn(|w| word(out, 4 * k + w)) };
    assert_eq!([got(0)[2], got(1)[2], got(2)[2]], [0, 0, 0x8000_0000], "the greater of two zeros");
    assert_eq!([got(0)[3], got(1)[3]], [0x8000_0000, 0x8000_0000], "the lesser of two zeros");
    assert!(got(4)[0] & 0x7fff > 0x7c00, "no number stays none");
    assert_eq!([got(5)[0], got(6)[0]], [0x7c00, 0xfc00], "the infinities");
    for k in halves.clone() {
        let h = (k - halves.start) as u32;
        assert_eq!(got(k)[..2], [h, h], "a half stays as it is");
    }
    // Of the normal halves and of the denormal ones: how far off on average and at most, and how far the cut alone.
    let mut all = [[0f64; 4]; 2];
    for k in floats.clone() {
        let x = f64::from(f32::from_bits(words[k]));
        let unit = 2f64.powi((x.abs().log2().floor() as i32).max(-14) - 10);
        let off = |h: u32| (widened(h) - x) / unit * x.signum();
        assert!((-1.0..=0.0).contains(&off(got(k)[1])), "the card cuts: {x} {:#x}", got(k)[1]);
        let by = off(got(k)[0]);
        let of = &mut all[usize::from(x.abs() < 2f64.powi(-14))];
        *of = [of[0] + by, of[1].max(by.abs()), of[2] + off(got(k)[1]), of[3] + 1.0];
    }
    let [normal, small] = all.map(|[sum, most, cut, n]| [sum / n, most, cut / n]);
    println!("off in the last bit on average, at most, the card's cut on average: normal halves {normal:.3?}, denormal {small:.3?}");
    assert!(normal[1] < 0.7 && normal[0].abs() < 0.02 && small[1] < 1.0, "{normal:?} {small:?}");
}
