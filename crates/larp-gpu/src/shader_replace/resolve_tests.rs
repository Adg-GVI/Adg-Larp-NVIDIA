//! C3HUNT (`docs/topics/bounced-light.md` "The light's memory"): the resolve of the bounced light, `shaders/replace/34fb51b8a0312e82.compute.hlsl`
//! whole, on the card: a wall ten metres off that the camera rests on, all of it long in the picture but a patch in its middle, which is new.
//! In light that is grainy but constant the patch's memory becomes whole; the shade it has when it is new and that lifts is lost.
//! By our rule, by the plain mean (`lightlater=1`), and by the rule of run c3hunt22, which cut a growing memory short where a test took the
//! light for changing.

use super::{inputs, load};
use crate::ported::testcard::{Card, word};
use std::collections::BTreeSet;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const HASH: &str = "34fb51b8a0312e82";
/// Where its two sums stand in the counters' buffer, behind the lamps' (`super::SUMS_AT`).
const SUMS: u32 = 0x9b8b8;
const VIEWS: D3D12_DESCRIPTOR_HEAP_TYPE = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;

fn set(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join(name)
}

fn text() -> String {
    std::fs::read_to_string(set("replace").join(format!("{HASH}.compute.hlsl"))).expect("the file").replace('\r', "")
}

/// `source` compiled as the build compiles the set, given to `with`.
fn compiled<T>(source: &str, with: impl Fn(&Path) -> T) -> T {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let exe = std::env::current_exe().expect("the test's path");
    let dir = exe.parent().expect("its folder").join(format!("c3hunt-resolve-test-{}-{}", std::process::id(), MADE.fetch_add(1, Relaxed)));
    std::fs::create_dir_all(&dir).expect("made");
    let (from, to) = (dir.join("resolve.hlsl"), dir.join(format!("{HASH}.compute.dxil")));
    std::fs::write(&from, source).expect("written");
    let run = std::process::Command::new(super::tests::dxc_exe())
        .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect", "-D", "LARP_COUNTS"])
        .arg(&from)
        .arg("-Fo")
        .arg(&to)
        .output()
        .expect("dxc runs");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let got = with(&to);
    std::fs::remove_dir_all(&dir).ok();
    got
}

/// The one line of the program that says what a growing memory's newest frame weighs, and the rule of c3hunt22 in its place (the disc's nine
/// places are all of the wall here, so the six it asked for are always there).
const OURS: &str = "                    frames = mem_growing(count);\n";
const CUT_SHORT: &str = "
    float lasting = mem_lasting(curDiffTex, curDiffTex, curDiffTex, false, false, prevDiffTex, prevDiffTex, prevDiffTex, depthTex, gbufMatTex, prevDepthTex,
                                prevMetaTex, int2(pix), int2(maxCoord), holdShift, linearZ, cam8.xy, surfaceClass, expCur.x, prevExp, 0.0f, 0.0f, turn);
    count = min(count, 1.0f / lerp(1.0f / (float)HOLD_FRAMES, 1.0f / clamp((float)titleHist, 1.0f, MEM_LEAST), saturate(2.0f * abs(lasting))));
    frames = count;
";

/// The picture, and the patch in it.
const WIDE: usize = 256;
const HIGH: usize = 128;
const PATCH: [usize; 4] = [48, 208, 16, 112];

fn new_ground(x: usize, y: usize) -> bool {
    (PATCH[0]..PATCH[1]).contains(&x) && (PATCH[2]..PATCH[3]).contains(&y)
}

/// The textures: what the title's passes made of the frame, then the two histories of four, one read while the other is written.
const TEXTURES: [(DXGI_FORMAT, usize); 16] = [
    (DXGI_FORMAT_R32_FLOAT, 4),           // the depth
    (DXGI_FORMAT_R32G32_UINT, 8),         // the material's word, in the second channel
    (DXGI_FORMAT_R32G32_FLOAT, 8),        // the motion
    (DXGI_FORMAT_R32G32B32A32_FLOAT, 16), // the normal
    (DXGI_FORMAT_R32_UINT, 4),            // the roughness
    (DXGI_FORMAT_R32G32_UINT, 8),         // which lights a pixel has
    (DXGI_FORMAT_R32G32B32A32_FLOAT, 16), // the new matte light
    (DXGI_FORMAT_R32G32B32A32_FLOAT, 16), // the translucent light's output
    (DXGI_FORMAT_R32_FLOAT, 4),           // the histories: depth,
    (DXGI_FORMAT_R8_UINT, 1),             // class, roughness and the memory's state,
    (DXGI_FORMAT_R32G32_FLOAT, 8),        // normal,
    (DXGI_FORMAT_R32G32B32A32_FLOAT, 16), // matte light
    (DXGI_FORMAT_R32_FLOAT, 4),
    (DXGI_FORMAT_R8_UINT, 1),
    (DXGI_FORMAT_R32G32_FLOAT, 8),
    (DXGI_FORMAT_R32G32B32A32_FLOAT, 16),
];
const LIGHT: usize = 6;
const OUT: usize = 7;
const HISTORY: usize = 8;
/// The heap: a texture's shader view, its unordered view, the constants, and nothing at all to read and to write.
const UNORDERED: u32 = 16;
const BLOCKS: u32 = 32;
const NO_OUTPUT: u32 = 62;
const NOTHING: u32 = 63;
/// The constants, a block of 1024 words each.
const CAMERA: u32 = 0;
const EXPOSURE: u32 = 1;
const MAIN: u32 = 2;
const BEFORE: u32 = 3;
const NONE: u32 = 4;

fn whole(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    }
}

/// What the resolve left of a frame: each pixel's state and light, and what its counters added.
struct Frame {
    states: Vec<u8>,
    light: Vec<f32>,
    growing: u64,
    leaning: u64,
}

impl Frame {
    /// The mean over the patch, without its edge, whose pixels find a neighbour's memory (`hold_search`).
    fn of_patch(&self, by: impl Fn(usize) -> f64) -> f64 {
        let within = |k: usize, by: usize| new_ground((k % WIDE).wrapping_sub(by), (k / WIDE).wrapping_sub(by)) && new_ground(k % WIDE + by, k / WIDE + by);
        let at: Vec<usize> = (0..WIDE * HIGH).filter(|k| within(*k, 8)).collect();
        at.iter().map(|k| by(*k)).sum::<f64>() / at.len() as f64
    }

    /// The share of the patch whose memory still grows, in per cent, and how much darker than 1 it is.
    fn grows(&self) -> f64 {
        self.of_patch(|k| if self.states[k] < 8 { 100.0 } else { 0.0 })
    }

    fn dark(&self) -> f64 {
        self.of_patch(|k| 100.0 * (1.0 - f64::from(self.light[k])))
    }

    /// How far its pixels are off the light it has, in per cent: the grain.
    fn grain(&self) -> f64 {
        100.0 * self.of_patch(|k| (1.0 - f64::from(self.light[k])).powi(2)).sqrt()
    }
}

struct Wall {
    card: Card,
    root: ID3D12RootSignature,
    ours: ID3D12PipelineState,
    cut_short: ID3D12PipelineState,
    textures: Vec<ID3D12Resource>,
    heap: ID3D12DescriptorHeap,
    constants: (ID3D12Resource, *mut u8, u64),
    tables: (ID3D12Resource, *mut u8, u64),
    shifts: (ID3D12Resource, *mut u8, u64),
    /// The counters, in the card's memory as the game has them, and what of them came back.
    counts: ID3D12Resource,
    back: (ID3D12Resource, *mut u8, u64),
    /// Rows on their way to or from a texture.
    rows: (ID3D12Resource, *mut u8, u64),
}

fn put(to: *mut u8, word: usize, value: u32) {
    // SAFETY: inside the caller's mapped buffer.
    unsafe { to.cast::<u32>().add(word).write_volatile(value) };
}

impl Wall {
    fn new() -> Wall {
        let card = Card::new();
        let device = card.device.clone();
        let root_view = |kind, register| D3D12_ROOT_PARAMETER1 {
            ParameterType: kind,
            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: register, RegisterSpace: 1, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let params = [
            D3D12_ROOT_PARAMETER1 {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 8 } },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 252),
            root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 253),
            root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 252),
        ];
        let samplers = [0, 1].map(|register| D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_POINT,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxLOD: f32::MAX,
            ShaderRegister: register,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        });
        let (root, _) = crate::pipeline::host::root_signature(&device, &params, &samplers, true).expect("a root signature");
        let pipeline = |source: &str| {
            assert_eq!(source.matches("NULL_SLOT = 999999u;").count(), 1);
            let source = source.replace("NULL_SLOT = 999999u;", &format!("NULL_SLOT = {NOTHING}u;"));
            let code = compiled(&source, |to| std::fs::read(to).expect("compiled"));
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer the description never releases.
                pRootSignature: unsafe { std::mem::transmute_copy(&root) },
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            };
            // SAFETY: a live description.
            unsafe { device.CreateComputePipelineState::<ID3D12PipelineState>(&desc) }.expect("a pipeline")
        };
        let text = text();
        assert_eq!(text.matches(OURS).count(), 1, "the line of the rule");
        let (ours, cut_short) = (pipeline(&text), pipeline(&text.replace(OURS, CUT_SHORT)));
        let textures: Vec<ID3D12Resource> = TEXTURES
            .iter()
            .map(|(format, _)| {
                let mut made: Option<ID3D12Resource> = None;
                // SAFETY: plain creation into our own out value. (Any state in each list without a barrier.)
                unsafe {
                    device.CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                            Width: WIDE as u64,
                            Height: HIGH as u32,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: *format,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
                            ..Default::default()
                        },
                        D3D12_RESOURCE_STATE_COMMON,
                        None,
                        &mut made,
                    )
                }
                .expect("a texture");
                made.expect("a texture")
            })
            .collect();
        let (constants, tables, shifts) = (card.shared(4096 * 5), card.shared(4096), card.shared(4096));
        let (back, rows) = (card.shared(4096), card.shared((WIDE * HIGH * 16) as u64));
        let mut counts: Option<ID3D12Resource> = None;
        // SAFETY: a plain creation into our own out value.
        unsafe {
            device.CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &crate::ported::testcard::buffer_desc(u64::from(super::STATE_BYTES), D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut counts,
            )
        }
        .expect("the counters' buffer");
        let counts = counts.expect("a buffer");
        // SAFETY: plain creations of a heap and of views in it, of resources that live as long as it.
        let heap = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: VIEWS,
                    NumDescriptors: NOTHING + 1,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .expect("a heap");
            let (start, step) = (heap.GetCPUDescriptorHandleForHeapStart().ptr, device.GetDescriptorHandleIncrementSize(VIEWS) as usize);
            let slot = |k: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start + k as usize * step };
            let empty = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_FLOAT,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
            };
            for k in 0..=NOTHING {
                device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&empty), slot(k));
            }
            for (k, texture) in textures.iter().enumerate() {
                device.CreateShaderResourceView(texture, None, slot(k as u32));
                device.CreateUnorderedAccessView(texture, None::<&ID3D12Resource>, None, slot(UNORDERED + k as u32));
            }
            for block in 0..5 {
                let words = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV { FirstElement: 1024 * u64::from(block), NumElements: 1024, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAG_RAW },
                    },
                };
                device.CreateShaderResourceView(&constants.0, Some(&words), slot(BLOCKS + block));
            }
            let none = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_FLOAT,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV::default() },
            };
            device.CreateUnorderedAccessView(None::<&ID3D12Resource>, None::<&ID3D12Resource>, Some(&none), slot(NO_OUTPUT));
            heap
        };
        let mut wall = Wall { card, root, ours, cut_short, textures, heap, constants, tables, shifts, counts, back, rows };
        wall.stand();
        wall
    }

    /// The constants, the title's two tables (the second for each of the histories) and what of the scene no frame changes.
    fn stand(&mut self) {
        let across = WIDE as f32 / HIGH as f32 * 0.5;
        let floats: [(u32, u32, &[f32]); 10] = [
            // (one over what is left to 1 of the depth is the distance; the rays through the picture; the motion as it is)
            (CAMERA, 8, &[1.0, 0.0, across, 0.0, 0.0, 0.0, 0.5, 0.0]),
            (CAMERA, 40, &[0.0, 0.0, 1.0]),
            (CAMERA, 76, &[1.0, 1.0]),
            (EXPOSURE, 0, &[1.0, 1.0]),
            (MAIN, 16, &[WIDE as f32, HIGH as f32, 1.0 / WIDE as f32, 1.0 / HIGH as f32]),
            // (what tells one depth from another at rest, how much the normal's turn counts, the same in motion)
            (MAIN, 124, &[20.0]),
            (MAIN, 140, &[1.0]),
            (MAIN, 264, &[20.0, 0.0]),
            (MAIN, 488, &[1.0]),
            (BEFORE, 416, &[1.0 / across, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
        ];
        for (block, byte, values) in floats {
            for (k, v) in values.iter().enumerate() {
                put(self.constants.1, (1024 * block + byte / 4) as usize + k, v.to_bits());
            }
        }
        for (byte, value) in [(32, 1), (132, 64), (136, 64)] {
            put(self.constants.1, (1024 * MAIN + byte / 4) as usize, value);
        }
        for word in 0..768 {
            put(self.tables.1, word, NOTHING);
        }
        let table = |word: usize, entries: &[(usize, u32)]| entries.iter().for_each(|(byte, slot)| put(self.tables.1, word + byte / 32, *slot));
        table(0, &[(736, BLOCKS + EXPOSURE), (1216, BLOCKS + EXPOSURE), (1856, 1), (2080, 2), (2752, 0), (3840, BLOCKS + NONE), (3936, BLOCKS + NONE)]);
        for k in 0..2 {
            let (read, written) = ((HISTORY + 4 * k) as u32, UNORDERED + (HISTORY + 4 * (1 - k)) as u32);
            let word = 256 * (1 + k);
            table(word, &[608, 640, 736, 768, 800, 832].map(|byte| (byte, NO_OUTPUT)));
            table(word, &[(0, BLOCKS + CAMERA), (32, read), (64, 3), (128, read + 1), (192, 4), (256, 5), (288, read + 3), (448, read + 2)]);
            table(word, &[(480, LIGHT as u32), (512, written), (544, written + 1), (576, written + 2), (704, written + 3)]);
            table(word, &[(672, UNORDERED + OUT as u32), (864, BLOCKS + BEFORE), (896, BLOCKS + MAIN)]);
        }
        // Ten metres off; faces the camera (12 bits a side in three bytes: 0x800800); rough.
        self.fill(0, |_, _, to| to[..4].copy_from_slice(&0.9f32.to_le_bytes()));
        self.fill(1, |_, _, to| to.fill(0));
        self.fill(2, |_, _, to| to.fill(0));
        self.fill(3, |_, _, to| {
            for (k, v) in [0.0, 8.5 / 255.0, 128.5 / 255.0, 0.0f32].iter().enumerate() {
                to[4 * k..4 * k + 4].copy_from_slice(&v.to_le_bytes());
            }
        });
        self.fill(4, |_, _, to| to.copy_from_slice(&15u32.to_le_bytes()));
        self.fill(5, |_, _, to| to.fill(0));
    }

    fn placed(&self, k: usize) -> D3D12_TEXTURE_COPY_LOCATION {
        let (format, bytes) = TEXTURES[k];
        D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as in [`whole`].
            pResource: unsafe { std::mem::transmute_copy::<ID3D12Resource, ManuallyDrop<Option<ID3D12Resource>>>(&self.rows.0) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: WIDE as u32, Height: HIGH as u32, Depth: 1, RowPitch: (WIDE * bytes) as u32 },
                },
            },
        }
    }

    /// Texture `k` of `of`'s texels.
    fn fill(&mut self, k: usize, of: impl Fn(usize, usize, &mut [u8])) {
        let bytes = TEXTURES[k].1;
        for at in 0..WIDE * HIGH {
            // SAFETY: inside the rows' mapped buffer, which no list reads now.
            of(at % WIDE, at / WIDE, unsafe { std::slice::from_raw_parts_mut(self.rows.1.add(at * bytes), bytes) });
        }
        // SAFETY: an open list and live resources, waited for.
        unsafe { self.card.list.CopyTextureRegion(&whole(&self.textures[k]), 0, 0, 0, &self.placed(k), None) };
        self.card.run();
    }

    fn read<T>(&mut self, k: usize, of: impl Fn(&[u8]) -> T) -> Vec<T> {
        let bytes = TEXTURES[k].1;
        // SAFETY: an open list and live resources, waited for; then the rows' mapped buffer.
        unsafe { self.card.list.CopyTextureRegion(&self.placed(k), 0, 0, 0, &whole(&self.textures[k]), None) };
        self.card.run();
        (0..WIDE * HIGH).map(|at| of(unsafe { std::slice::from_raw_parts(self.rows.1.add(at * bytes), bytes) })).collect()
    }

    fn counted(&mut self) -> [u64; 2] {
        // SAFETY: an open list and two live buffers that hold these bytes, waited for.
        unsafe { self.card.list.CopyBufferRegion(&self.back.0, 0, &self.counts, u64::from(SUMS), 16) };
        self.card.run();
        [0, 8].map(|byte| u64::from(word(self.back.1, byte / 4)) | u64::from(word(self.back.1, byte / 4 + 1)) << 32)
    }

    /// The program over the picture, reading history `side` and writing the other.
    fn record(&self, pipeline: &ID3D12PipelineState, later: f32, side: usize) {
        let words = [later.to_bits(), 0, 0, 0, 0, 32 * 256 * (1 + side as u32), 0, 0];
        // SAFETY: an open list; all it names lives until it ran.
        unsafe {
            let l = &self.card.list;
            l.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            l.SetComputeRootSignature(&self.root);
            l.SetPipelineState(pipeline);
            l.SetComputeRoot32BitConstants(0, 8, words.as_ptr().cast(), 0);
            l.SetComputeRootShaderResourceView(1, self.tables.2);
            l.SetComputeRootShaderResourceView(2, self.shifts.2);
            l.SetComputeRootUnorderedAccessView(3, self.counts.GetGPUVirtualAddress());
            l.Dispatch(WIDE as u32 / 8, HIGH as u32 / 4, 1);
        }
    }

    /// `frames` frames from the one in which the patch comes into the picture, of the light `light` says for a frame's pixels.
    fn play(&mut self, cut_short: bool, later: f32, frames: u32, mut light: impl FnMut(u32) -> Vec<f32>) -> Vec<Frame> {
        let bits = |v: f32| v.to_le_bytes();
        self.fill(HISTORY, |x, y, to| to.copy_from_slice(&bits(if new_ground(x, y) { 0.0 } else { 10.0 })));
        self.fill(HISTORY + 1, |x, y, to| to[0] = if new_ground(x, y) { 0 } else { 11 });
        self.fill(HISTORY + 2, |_, _, to| to.copy_from_slice(&[bits(0.5), bits(0.5)].concat()));
        self.fill(HISTORY + 3, |_, _, to| to.copy_from_slice(&[bits(1.0); 4].concat()));
        (0..frames)
            .map(|n| {
                let new = light(n);
                self.fill(LIGHT, |x, y, to| to.copy_from_slice(&[bits(new[y * WIDE + x]); 4].concat()));
                put(self.constants.1, (1024 * MAIN + 40 / 4) as usize, 7000 + n);
                let (side, before) = ((n & 1) as usize, self.counted());
                self.record(if cut_short { &self.cut_short } else { &self.ours }, later, side);
                self.card.run();
                let after = self.counted();
                let made = HISTORY + 4 * (1 - side);
                Frame {
                    states: self.read(made + 1, |b| b[0] & 15),
                    light: self.read(made + 3, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    growing: after[0] - before[0],
                    leaning: after[1] - before[1],
                }
            })
            .collect()
    }
}

/// The light a gather brings: 1, with a part common to a probe's 32 pixels, half of it the last frame's, that goes over into the next probe's,
/// and one of each pixel's own.
struct Grain {
    lot: u32,
    probes: Vec<f32>,
}

impl Grain {
    fn new() -> Grain {
        let mut grain = Grain { lot: 1, probes: vec![0.0; (WIDE / 32 + 2) * (HIGH / 32 + 2)] };
        (0..grain.probes.len()).for_each(|k| grain.probes[k] = grain.draw());
        grain
    }

    /// Of a mean of 0 and a spread of 1.
    fn draw(&mut self) -> f32 {
        (0..3)
            .map(|_| {
                self.lot = self.lot.wrapping_mul(1664525).wrapping_add(1013904223);
                (self.lot >> 8) as f32 / 8388608.0 - 1.0
            })
            .sum()
    }

    fn next(&mut self, probe: f32, pixel: f32) -> Vec<f32> {
        for k in 0..self.probes.len() {
            self.probes[k] = 0.5 * self.probes[k] + 0.75f32.sqrt() * self.draw();
        }
        let shift = [0, 1].map(|_| (16.0 + 2.0 * self.draw()) / 32.0);
        (0..WIDE * HIGH)
            .map(|k| {
                let [x, y] = [(k % WIDE, shift[0]), (k / WIDE, shift[1])].map(|(at, by)| at as f32 / 32.0 + by);
                let (a, b, f, g) = (x as usize, y as usize, x.fract(), y.fract());
                let at = |i: usize, j: usize| self.probes[(b + j) * (WIDE / 32 + 2) + a + i];
                let common = (1.0 - g) * ((1.0 - f) * at(0, 0) + f * at(1, 0)) + g * ((1.0 - f) * at(0, 1) + f * at(1, 1));
                (1.0 + probe * common + pixel * self.draw()).max(0.05)
            })
            .collect()
    }
}

/// A room the camera has just cut to: light that rests, with a probe's grain of 10 %. A memory needs 26 to 59 frames by the turn it
/// began at. By the rule of c3hunt22, which took the grain for a light that changes, it never got there.
#[test]
fn new_ground_in_grainy_light_becomes_whole() {
    let mut wall = Wall::new();
    let mut room = |cut_short, later| {
        let mut grain = Grain::new();
        wall.play(cut_short, later, 90, |_| grain.next(0.1, 0.05))
    };
    let (ours, mean, cut) = (room(false, 4.0), room(false, 1.0), room(true, 4.0));
    let shares = |f: &[Frame]| [8, 20, 30, 40, 50, 60, 89].map(|n| f[n].grows().round());
    println!("    resolve:: still growing, per cent, after 8 20 30 40 50 60 89 frames: ours {:?}, the plain mean {:?}, cut short {:?}", shares(&ours), shares(&mean), shares(&cut));
    let grain = |f: &[Frame]| [8, 16, 30, 45, 60, 89].map(|n| (100.0 * f[n].grain()).round() / 100.0);
    println!("    resolve:: grain, per cent, after 8 16 30 45 60 89 frames: ours {:?}, the plain mean {:?}, cut short {:?}", grain(&ours), grain(&mean), grain(&cut));
    for (rule, frames) in [("ours", &ours), ("the plain mean", &mean)] {
        assert!(frames[..20].iter().all(|f| f.grows() == 100.0), "{rule}: it is new");
        assert!(frames[60..].iter().all(|f| f.grows() == 0.0), "{rule}: {:?}", shares(frames));
    }
    assert!(ours.iter().zip(&mean).all(|(a, b)| a.of_patch(|k| f64::from(a.states[k].abs_diff(b.states[k]))) < 0.5 || a.grows() == 0.0), "the count is the mean's");
    // What the later frames' weight costs: a tenth to a fifth more grain while it grows, less than that once it is whole.
    assert!(ours[60].grain() < 1.25 * mean[60].grain(), "{:?} {:?}", grain(&ours), grain(&mean));
    assert!(cut[60..].iter().all(|f| f.grows() > 50.0), "the fault, by the rule of c3hunt22: {:?}", shares(&cut));
}

/// The road behind a car: new ground in a shade of 55 % that lifts within some 20 frames. As a plain mean of its frames the memory keeps a
/// third of it for as long.
#[test]
fn new_ground_loses_the_shade_that_lifts() {
    let mut wall = Wall::new();
    let mut road = |cut_short, later| {
        let mut grain = Grain::new();
        wall.play(cut_short, later, 40, |n| {
            let shade = 0.55 * (-(n as f32) / 7.0).exp();
            grain.next(0.02, 0.02).iter().enumerate().map(|(k, v)| if new_ground(k % WIDE, k / WIDE) { v * (1.0 - shade) } else { *v }).collect()
        })
    };
    let (ours, mean, cut) = (road(false, 4.0), road(false, 1.0), road(true, 4.0));
    let dark = |f: &[Frame]| [3, 5, 8, 12, 17, 22, 30].map(|n| (10.0 * f[n].dark()).round() / 10.0);
    println!("    resolve:: darker, per cent, 3 5 8 12 17 22 30 frames after: ours {:?}, the plain mean {:?}, cut short {:?}", dark(&ours), dark(&mean), dark(&cut));
    assert!(ours[22..].iter().all(|f| f.dark() < 8.0), "{:?}", dark(&ours));
    assert!(mean[22].dark() > 15.0, "the fault, by the plain mean: {:?}", dark(&mean));
}

/// The counters: every pixel whose memory grows, each frame, and those whose newest frame weighs more than in the mean.
#[test]
fn the_counters_tell_what_grows() {
    let mut wall = Wall::new();
    for (later, leans) in [(4.0, true), (1.0, false)] {
        let mut grain = Grain::new();
        let frames = wall.play(false, later, 62, |_| grain.next(0.05, 0.02));
        for n in 2..62 {
            let grew = frames[n - 1].states.iter().filter(|s| **s < 8).count() as u64;
            assert_eq!((frames[n].growing, frames[n].leaning), (grew, if leans { grew } else { 0 }), "frame {n}, lightlater={later}");
        }
        assert!(frames[2].growing > 13_000 && frames[61].growing == 0, "lightlater={later}: {} {}", frames[2].growing, frames[61].growing);
    }
}

/// It binds what its translation binds and the counters, and adds its two sums where its file says.
#[test]
fn the_resolve_binds_and_counts_what_its_files_say() {
    let text = text();
    let file = compiled(&text, |to| load(to).unwrap_or_else(|e| panic!("{e}")).1);
    let bound: BTreeSet<_> = file.bindings.iter().flat_map(|b| (b.lower..=b.upper).map(|r| (b.kind, b.space, r))).collect();
    // Kind (1 sampler, 2 constants, 4 raw view, 7 raw unordered view), space, register.
    assert_eq!(bound, BTreeSet::from([(1, 0, 0), (1, 0, 1), (2, 0, 0), (4, 1, 252), (4, 1, 253), (7, 1, 252)]));
    let given = std::fs::read_to_string(set("replace").join(format!("{HASH}.compute.inputs"))).expect("the file");
    let declared = inputs(&given).expect("it reads");
    assert!(!declared.as_translation, "its text reads every entry as a view");
    let blocks: Vec<_> = declared.counts.iter().flat_map(|c| c.blocks()).map(|c| (c.byte, c.names.join(" "))).collect();
    assert_eq!(blocks, [(SUMS, "resolve_growing resolve_leaning".to_owned())]);
    for (byte, sum) in [(SUMS, "growing"), (SUMS + 8, "leaning")] {
        assert_eq!(text.matches(&format!("larp_counts.InterlockedAdd64({byte:#x}u, uint64_t({sum}), before);")).count(), 1, "{sum}");
    }
}
