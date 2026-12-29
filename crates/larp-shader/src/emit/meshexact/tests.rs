// C4SECOND. SPDX-License-Identifier: GPL-3.0-or-later
//! What a mesh program with its own counts sends and draws. After Darner's 0902278d (trustno1-coder).

use super::OUTCOME;
use crate::emit::bitcode::opt;
use crate::emit::validator::Validator;
use crate::emit::{HostShader, emit, with_passes};
use crate::native::{HwStage, MeshIo, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource};
use crate::{io, ir, resource, structure};

const S_ENDPGM: u32 = 0xBF81_0000;

/// SOP1 `s_mov_b32 sdst, src0`.
const fn s_mov_b32(sdst: u8, src0: u8) -> u32 {
    0xBE80_0000 | (sdst as u32) << 16 | 0x03 << 8 | src0 as u32
}

/// SMEM `s_load_dwordx4 s[dst:dst+3], s[base:base+1], 0` (soffset = null).
const fn s_load_dwordx4(dst: u8, base: u8) -> [u32; 2] {
    [0x3D << 26 | 0x02 << 18 | (dst as u32) << 6 | (base as u32 >> 1), 125 << 25]
}

/// VOP1 `op vdst, src0` (`src0`: 0..105 = SGPR, 256..511 = VGPR).
const fn vop1(op: u16, vdst: u8, src0: u16) -> u32 {
    0x7E00_0000 | (vdst as u32) << 17 | (op as u32) << 9 | (src0 as u32 & 0x1FF)
}

const fn vgpr(n: u8) -> u16 {
    256 + n as u16
}

const fn sgpr(n: u8) -> u16 {
    n as u16
}

/// VOPC `v_cmp_eq_u32 vcc_lo, k, v0` (`k` an inline constant 0..=64; v0: the thread's id).
const fn v_cmp_eq_v0(k: u32) -> u32 {
    0x7C00_0000 | 0xC2 << 17 | (128 + k)
}

/// SOP1 `s_and_saveexec_b32 s<sdst>, vcc_lo`.
const fn s_and_saveexec_vcc(sdst: u32) -> u32 {
    0xBE80_0000 | sdst << 16 | 0x3C << 8 | VCC_LO
}

/// SOP2 `s_or_b32 exec_lo, exec_lo, s<s>`.
const fn s_or_exec(s: u32) -> u32 {
    0x8000_0000 | 0x10 << 23 | EXEC_LO << 16 | s << 8 | EXEC_LO
}

/// SOPP `s_cbranch_execz` `skip` dwords ahead of the next instruction.
const fn s_cbranch_execz(skip: u32) -> u32 {
    0xBF80_0000 | 8 << 16 | skip
}

/// `s[dst..], s[base:base+3], s<soffset>`.
const fn s_buffer_load_at(op: u32, dst: u8, base: u8, soffset: u8) -> [u32; 2] {
    [0x3D << 26 | (op & 0xFF) << 18 | (dst as u32) << 6 | (base as u32 >> 1), (soffset as u32) << 25]
}

const VCC_LO: u32 = 106;

const EXEC_LO: u32 = 126;

/// SOP2 `op sdst, ssrc0, ssrc1` (sources by operand code: 128 + n the integer n).
const fn sop2(op: u32, sdst: u32, ssrc0: u32, ssrc1: u32) -> u32 {
    0x8000_0000 | op << 23 | sdst << 16 | ssrc1 << 8 | ssrc0
}

/// VOP2 `op vdst, src0, v<vsrc1>`.
const fn vop2(op: u32, vdst: u32, src0: u32, vsrc1: u32) -> u32 {
    op << 25 | vdst << 17 | vsrc1 << 9 | src0
}

/// VOPC `v_cmp_gt_u32 vcc_lo, s<n>, v0`.
const fn v_cmp_gt_v0(n: u32) -> u32 {
    0x7C00_0000 | 0xC4 << 17 | n
}

const DS_READ_B32: u32 = 0x36 << 26 | 0x36 << 18;
const S_ADD_U32: u32 = 0x00;

const S_OR_B32: u32 = 0x10;

const S_LSHL_B32: u32 = 0x1E;

const S_LSHR_B32: u32 = 0x20;

const V_ADD_NC_U32: u32 = 0x25;

const V_READFIRSTLANE_B32: u16 = 0x002;

/// `s_or_b32 m0, s20, s23; s_sendmsg GS_ALLOC_REQ`.
const ALLOC_REQ: [u32; 2] = [sop2(S_OR_B32, 124, 20, 23), 0xBF90_0009];

/// A console mesh program of 128 threads (four waves of 32), at most 128 vertices and 128
/// primitives, that draws a strip over the target. User data: four root constants in
/// `s8..s11`, a table of one buffer in `s12`. The thread's number is in `v0` and its wave's
/// first in `s4`; `counts` then makes the vertex count in `s20` and the primitive count in
/// `s21`, thread 0 sends them, thread n exports primitive n if it is below `s21` and vertex
/// n if it is below `s20`.
fn mesh_words(counts: &[u32]) -> Vec<u32> {
    words_with(counts, false)
}

/// [`mesh_words`]; with `bands` group n's strip is the nth sixteenth of the target from below, at a depth worked out in several steps.
fn words_with(counts: &[u32], bands: bool) -> Vec<u32> {
    let mut words = vec![s_mov_b32(13, 0x80)];
    if bands {
        // s25 = first lane's v5 (128 * the group) >> 7
        words.extend([vop1(V_READFIRSTLANE_B32, 24, vgpr(5)), sop2(S_LSHR_B32, 25, 24, 135)]);
    }
    // v_mbcnt_lo_u32_b32 v0, -1, 0
    words.extend([0xD765_0000, 193 | 128 << 9]);
    // s_bfe_u32 s4, s3, 0x40018 (the wave's index); s_lshl_b32 s4, s4, 5
    words.extend([sop2(0x27, 4, 3, 255), 0x0004_0018, sop2(S_LSHL_B32, 4, 4, 133)]);
    words.push(vop2(V_ADD_NC_U32, 0, 4, 0));
    words.extend_from_slice(counts);
    words.extend([v_cmp_eq_v0(0), s_and_saveexec_vcc(22), s_cbranch_execz(3)]);
    words.push(sop2(S_LSHL_B32, 23, 21, 140));
    words.extend(ALLOC_REQ);
    words.push(s_or_exec(22));
    // v6 = v0 | (v0 + 1) << 10 | (v0 + 2) << 20
    words.extend([vop2(V_ADD_NC_U32, 6, 129, 0), vop2(0x1A, 6, 138, 6), vop2(V_ADD_NC_U32, 7, 130, 0)]);
    words.extend([vop2(0x1A, 7, 148, 7), vop2(0x1C, 6, 256 + 6, 7), vop2(0x1C, 6, 256 + 6, 0)]);
    // the position: x = v0 / 64 - 1, y = 1 or -1 (v0 odd or even), z = 0, w = 1
    words.extend([vop1(0x006, 1, vgpr(0)), vop2(0x08, 1, 255, 1), 0x3C80_0000, vop2(0x03, 1, 243, 1)]);
    if bands {
        // y = (s25 + (v0 & 1)) / 8 - 1
        words.extend([vop2(0x1B, 2, 129, 0), vop2(V_ADD_NC_U32, 2, 25, 2), vop1(0x006, 2, vgpr(2))]);
        words.extend([vop2(0x08, 2, 255, 2), 0x3E00_0000, vop2(0x03, 2, 243, 2)]);
    } else {
        words.extend([vop2(0x1B, 2, 129, 0), vop1(0x006, 2, vgpr(2)), vop2(0x08, 2, 244, 2), vop2(0x03, 2, 243, 2)]);
    }
    words.extend([vop1(0x001, 3, 128), vop1(0x001, 4, 242)]);
    if bands {
        // z = (x / 3 + 0.41 + y * 0.1234567)^2, w = x * 0.07 + 1: products and sums whose bits a fused or reordered one changes
        words.extend([vop2(0x08, 3, 255, 1), 0x3EAA_AAAB, vop2(0x03, 3, 255, 3), 0x3ED1_EB85, vop2(0x08, 8, 255, 2), 0x3DFC_D6E6]);
        words.extend([vop2(0x03, 3, 256 + 3, 8), vop2(0x08, 3, 256 + 3, 3), vop2(0x08, 4, 255, 1), 0x3D8F_5C29, vop2(0x03, 4, 242, 4)]);
    }
    // exp prim v6; exp pos0 v1, v2, v3, v4 done
    words.extend([v_cmp_gt_v0(21), s_and_saveexec_vcc(22), 0xF800_0141, 6, s_or_exec(22)]);
    words.extend([v_cmp_gt_v0(20), s_and_saveexec_vcc(22), 0xF800_08CF, 0x0403_0201, s_or_exec(22)]);
    words.push(S_ENDPGM);
    words
}

/// `words` as [`mesh_words`]' program, translated with `opt::COUNTS`
/// `on` or not, and validated where `dxil.dll` is (which refuses a write that the counts' call does not
/// dominate): the shader, and what became of its counts (`exact`, or why it keeps the maxima).
fn mesh_shader(words: &[u32], on: bool) -> (HostShader, &'static str) {
    shader_with(words, if on { opt::COUNTS } else { opt::MESH })
}

/// [`mesh_shader`] with these passes.
fn shader_with(words: &[u32], bits: u32) -> (HostShader, &'static str) {
    let native = NativeProgram {
        stage: HwStage::Ms,
        wave64: false,
        vgprs: 8,
        layout: vec![
            RootParam { root: RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 },
            RootParam { root: RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
        ],
        used: vec![UsedResource {
            kind: ResourceType::Srv,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 0,
            dwords: 4,
            user_data: 4,
            slot: 1,
        }],
        io: StageIo::Ms(MeshIo {
            outputs: Vec::new(),
            clip_cntl: 0,
            threads: 128,
            max_vertices: 128,
            max_primitives: 128,
            topology: 2,
            // (The validator refuses group memory that is declared and not used.)
            lds_bytes: if words.contains(&DS_READ_B32) { 4 } else { 0 },
        }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    // The output signature: one element, the position (float4 in row 0).
    let mut position: Vec<u8> = [1u32, 8, 0, 40, 0, 1, 3, 0, 0xF, 0].iter().flat_map(|w| w.to_le_bytes()).collect();
    position.extend_from_slice(b"SV_Position\0");
    let c = crate::dxbc::Container {
        digest: [0; 16],
        version: (0, 0),
        size: 0,
        parts: vec![crate::dxbc::Part { fourcc: crate::dxbc::FourCC::OSG1, offset: 0, data: &position }],
        raw: &[],
    };
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
    let io = io::raise(&p, &native).expect("io::raise");
    OUTCOME.set("off");
    let shader = with_passes(bits, || emit(&c, &native, &p, &st, &io, &res).expect("emit"));
    if let Ok(mut v) = Validator::load(Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    (shader, OUTCOME.get())
}

/// Counts straight from user data.
fn counts_of_user_data() -> Vec<u32> {
    vec![s_mov_b32(20, 8), s_mov_b32(21, 9)]
}

/// Counts loaded by the group's number (`v5` through a first-lane read), as a meshlet's
/// header is: scalar loads from the table's buffer.
fn counts_of_the_groups_record() -> Vec<u32> {
    let mut c = vec![vop1(V_READFIRSTLANE_B32, 6, vgpr(5)), sop2(S_LSHL_B32, 7, 6, 130)];
    c.extend_from_slice(&s_load_dwordx4(16, 12));
    c.extend_from_slice(&s_buffer_load_at(0x08, 20, 16, 6));
    c.extend_from_slice(&s_buffer_load_at(0x08, 21, 16, 7));
    c
}

/// The vertex count of one of two user-data dwords, by a branch on a third.
fn counts_joined(test: u32) -> Vec<u32> {
    vec![
        s_mov_b32(20, 8),
        s_mov_b32(21, 9),
        // s_cmp_eq_u32 s<test>, 0; s_cbranch_scc1 over the move
        0xBF00_0000 | 0x06 << 16 | 128 << 8 | test,
        0xBF80_0000 | 5 << 16 | 1,
        s_mov_b32(20, 10),
    ]
}

/// Counts every thread of the group makes alike are the ones the host is given: one call,
/// before any output is written.
#[test]
fn c4second_a_mesh_program_sends_its_own_counts_where_the_group_has_them_alike() {
    let through_vgprs = vec![
        vop1(0x001, 1, sgpr(8)),
        vop2(V_ADD_NC_U32, 1, 129, 1),
        vop1(V_READFIRSTLANE_B32, 20, vgpr(1)),
        s_mov_b32(21, 9),
    ];
    // v_cmp_eq_u32 vcc, 0, v2 of a user-data dword; v_cndmask_b32 v1, s9, v1, vcc
    let selected = vec![
        vop1(0x001, 1, sgpr(8)),
        vop1(0x001, 2, sgpr(10)),
        0x7C00_0000 | 0xC2 << 17 | 2 << 9 | 128,
        vop2(0x01, 1, 9, 1),
        vop1(V_READFIRSTLANE_B32, 20, vgpr(1)),
        s_mov_b32(21, 9),
    ];
    for (name, counts) in [
        ("user data", counts_of_user_data()),
        ("the group's record", counts_of_the_groups_record()),
        ("a join by user data", counts_joined(11)),
        ("a first-lane read of a uniform VGPR", through_vgprs),
        ("a select by a uniform compare", selected),
    ] {
        let words = mesh_words(&counts);
        let (exact, outcome) = mesh_shader(&words, true);
        assert_eq!(outcome, "exact", "{name}");
        assert_ne!(exact.dxil, mesh_shader(&words, false).0.dxil, "{name}");
    }
}

/// Counts that may differ between two threads or waves of the group, or that are not made
/// where every lane goes before any export: the translation of the switch off, byte for byte.
#[test]
fn c4second_a_mesh_program_whose_counts_are_not_the_groups_keeps_the_maxima() {
    let primitives = s_mov_b32(21, 9);
    let not_alike = "counts not the group's";
    // a VGPR some lanes write anew: v_cmp_eq_u32 vcc, 0, v0 and EXEC around the write
    let mut part_written = vec![vop1(0x001, 1, sgpr(8)), v_cmp_eq_v0(0), s_and_saveexec_vcc(22)];
    part_written.extend([vop1(0x001, 1, sgpr(10)), s_or_exec(22), vop1(V_READFIRSTLANE_B32, 20, vgpr(1)), primitives]);
    // v_mov_b32 v1, 0; ds_read_b32 v2, v1
    let shared = vec![vop1(0x001, 1, 128), DS_READ_B32, 2 << 24 | 1, vop1(V_READFIRSTLANE_B32, 20, vgpr(2)), primitives];
    // v_cndmask_b32 v1, 3, v1, vcc by v_cmp_eq_u32 vcc, 0, v0
    let selected = vec![v_cmp_eq_v0(0), vop1(0x001, 1, 128), vop2(0x01, 1, 131, 1), vop1(V_READFIRSTLANE_B32, 20, vgpr(1)), primitives];
    let mut twice = counts_of_user_data();
    twice.extend([sop2(S_LSHL_B32, 23, 21, 140), ALLOC_REQ[0], ALLOC_REQ[1]]);
    let mut exported = counts_of_user_data();
    exported.extend([vop1(0x001, 6, 128), 0xF800_0141, 6]);
    for (name, counts, why) in [
        ("the wave's index", vec![sop2(S_ADD_U32, 20, 8, 4), primitives], not_alike),
        ("the first lane's thread number", vec![vop1(V_READFIRSTLANE_B32, 20, vgpr(0)), primitives], not_alike),
        ("a join by the wave's index", counts_joined(4), not_alike),
        ("a VGPR written in some lanes", part_written, not_alike),
        ("group-shared memory", shared, not_alike),
        ("a select by a lane mask", selected, not_alike),
        ("two requests", twice, "requests"),
        ("an export before the request", exported, "export not behind"),
    ] {
        let words = mesh_words(&counts);
        let (on, outcome) = mesh_shader(&words, true);
        assert_eq!(outcome, why, "{name}");
        let (off, outcome) = mesh_shader(&words, false);
        assert_eq!(outcome, "off", "{name}");
        assert!(on.dxil == off.dxil, "{name}: not the translation of the switch off");
    }
}

#[cfg(feature = "host")]
mod card {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::core::Interface;

    use super::*;
    use crate::emit::bitcode::sameness::{LANES, UNMESHED};
    use crate::emit::host::{Host, depth_ps};

    fn buffer(device: &ID3D12Device, bytes: u64, heap: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let props = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: if heap == D3D12_HEAP_TYPE_DEFAULT {
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
            } else {
                D3D12_RESOURCE_FLAG_NONE
            },
            ..Default::default()
        };
        let mut r: Option<ID3D12Resource> = None;
        // SAFETY: valid descriptions and out pointer.
        unsafe { device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r) }
            .expect("CreateCommittedResource");
        r.expect("a buffer")
    }

    fn transition(r: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    // SAFETY: a borrowed pointer the barrier never releases.
                    pResource: unsafe { std::mem::transmute_copy(r) },
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: from,
                    StateAfter: to,
                }),
            },
        }
    }

    /// The strip of [`mesh_words`] with each pair of counts, drawn on the card
    /// with the program's own counts and with the maxima: the same picture; and where the device
    /// counts mesh primitives, it is given the program's number of them, not 128.
    #[test]
    fn c4second_a_mesh_programs_own_counts_draw_what_the_maxima_draw() {
        let words = mesh_words(&counts_of_user_data());
        let (exact, outcome) = mesh_shader(&words, true);
        assert_eq!(outcome, "exact");
        let maxima = mesh_shader(&words, false).0;
        // Counts, and those drawn with the maxima for the same picture: fewer primitives where
        // the last ones name vertices past the count (the maxima form draws them from vertices
        // nobody wrote; the console's program never sends such counts). The last are past the
        // declared maxima.
        let cases = [
            ([128, 126], [128, 126]),
            ([66, 64], [66, 64]),
            ([40, 64], [40, 38]),
            ([3, 1], [3, 1]),
            ([33, 0], [33, 0]),
            ([0, 0], [0, 0]),
            ([0, 5], [0, 0]),
            ([200, 300], [128, 126]),
        ];
        let host = Host::new().expect("a device");
        let mut tier = D3D12_FEATURE_DATA_D3D12_OPTIONS7::default();
        // SAFETY: the structure the feature names, with its size.
        let known = unsafe {
            host.device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS7, (&raw mut tier).cast(), size_of_val(&tier) as u32)
        };
        assert!(known.is_ok() && tier.MeshShaderTier != D3D12_MESH_SHADER_TIER_NOT_SUPPORTED, "no mesh shaders");
        for (case, plain) in cases {
            let [a, b] = [(&exact, case), (&maxima, plain)]
                .map(|(s, counts)| draw_mesh(&host, s, counts, GROUPS).unwrap_or_else(|e| panic!("{case:?}: {e}")));
            assert!(a.0 == b.0, "{case:?}: another picture");
            let drawn = a.0.iter().filter(|&&w| w == 0).count();
            assert_eq!(drawn > 0, case[0] >= 3 && case[1] > 0, "{case:?}: {drawn} pixels");
            eprintln!("{case:?}: {drawn} pixels, mesh primitives {:?} against {:?}", a.1, b.1);
            if let (Some(own), Some(most)) = (a.1, b.1) {
                let want = if case[0] == 0 { 0 } else { u64::from(case[1].min(128)) };
                assert_eq!((own, most), (GROUPS * want, GROUPS * 128), "{case:?}");
            }
        }
    }

    /// C4MESH: a mesh program and the vertex program made of it draw the same, for groups that stand in one wave and draw
    /// each its own number of triangles, taken from the group's number by a first-lane read: of what the group has alike, and of
    /// what only the first thread of each wave has right. Each pixel has the same depth to the bit: a pass that draws a thing again
    /// at an equal depth may do it in the other form.
    #[test]
    fn c4mesh_a_mesh_program_as_a_vertex_program_draws_the_same() {
        // s6 = first lane's v<n> (v5: 128 * the group) >> 4; s20 = s6 + s8 vertices, s21 = s6 + s9 primitives
        let of = |n: u8| {
            vec![
                vop1(V_READFIRSTLANE_B32, 6, vgpr(n)),
                sop2(S_LSHR_B32, 6, 6, 132),
                sop2(S_ADD_U32, 20, 6, 8),
                sop2(S_ADD_U32, 21, 6, 9),
            ]
        };
        // v7 = first lane's v5 + (v0 & 31)
        let mut of_first = vec![vop1(V_READFIRSTLANE_B32, 6, vgpr(5)), vop2(0x1B, 7, 159, 0), vop2(V_ADD_NC_U32, 7, 6, 7)];
        of_first.extend(of(7));
        let by_group = [([10, 8], 1), ([10, 8], 2), ([10, 8], 9), ([10, 8], 15)];
        let host = Host::new().expect("a device");
        for (name, counts, cases, led) in [
            ("user data", counts_of_user_data(), [([128, 126], 3), ([66, 64], 1), ([3, 1], 40), ([33, 0], 3)], 0),
            ("the group's number", of(5), by_group, 0),
            ("the first thread's number", of_first, by_group, 1),
        ] {
            let words = words_with(&counts, true);
            let mesh = shader_with(&words, opt::MESH).0;
            LANES.set([0; 3]);
            let vertices = shader_with(&words, opt::VERTEX).0;
            assert_eq!(UNMESHED.get(), "a vertex program", "{name}");
            let [own, first, _] = LANES.get();
            assert!(own > 0 && first == led, "{name}: {own} first-lane reads the lane's own, {first} thread 0's");
            let mut last = 0;
            for (counts, groups) in cases {
                let [a, b] = [&mesh, &vertices]
                    .map(|s| draw_with(&host, s, &depth_ps(), counts, groups).unwrap_or_else(|e| panic!("{name} {counts:?}: {e}")).0);
                let drawn = |p: &[u32]| p.iter().filter(|&&w| w != 1f32.to_bits()).count();
                let depths: std::collections::BTreeSet<u32> = a.iter().copied().collect();
                assert!(depths.len() > drawn(&a) / 4, "{name}, {counts:?}: {} depths", depths.len());
                eprintln!("{name}, {counts:?}, {groups} groups: {} pixels, as vertices {}", drawn(&a), drawn(&b));
                assert!(a == b, "{name}, {counts:?}, {groups} groups: another picture or depth");
                assert!(name == "user data" || drawn(&a) > last, "{name}: more groups draw no more");
                last = drawn(&a);
            }
        }
    }

    /// Thread groups [`draw_mesh`] dispatches.
    const GROUPS: u64 = 3;

    /// Draws `shader` ([`mesh_shader`]) with `counts` in its first two root constants on `host`,
    /// `groups` groups (each an instance if it is a vertex program), over a target of 128 x 128 pixels cleared to 1, with a pixel shader
    /// that writes 0. The red of every pixel, and the primitives the mesh shader gave out where
    /// the device counts them.
    fn draw_mesh(host: &Host, shader: &HostShader, counts: [u32; 2], groups: u64) -> Result<(Vec<u32>, Option<u64>), String> {
        draw_with(host, shader, &super::super::super::host::stub_ps(), counts, groups)
    }

    /// [`draw_mesh`] with the pixel shader `ps`.
    fn draw_with(host: &Host, shader: &HostShader, ps: &HostShader, counts: [u32; 2], groups: u64) -> Result<(Vec<u32>, Option<u64>), String> {
        const SIDE: u32 = 128;
        const PITCH: u32 = SIDE * 16;
        let err = |e: windows::core::Error| e.message().to_string();
        let vertices = shader.dxil.windows(4).any(|w| w == b"GROU") && shader.dxil.windows(11).any(|w| w == b"SV_VertexID");
        let (root, pso) = if vertices { host.pipeline(shader, ps)? } else { host.mesh_pipeline(shader, ps)? };
        let device = &host.device;
        // SAFETY: D3D12 calls on live objects with valid descriptions; the list's resources
        // outlive its execution (waited for below).
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(err)?;
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(err)?;
            let list: ID3D12GraphicsCommandList6 =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).map_err(err)?;
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(SIDE),
                Height: SIDE,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let mut target: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut target)
                .map_err(err)?;
            let target = target.ok_or("no target")?;
            let targets: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 1,
                    ..Default::default()
                })
                .map_err(err)?;
            let rtv = targets.GetCPUDescriptorHandleForHeapStart();
            device.CreateRenderTargetView(&target, None, rtv);
            // (the root signature indexes both heaps: both must be bound)
            let [views, samplers] = [D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER].map(|kind| {
                device
                    .CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: kind,
                        NumDescriptors: 1,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .map_err(err)
            });
            let zeros = buffer(device, 1 << 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let back = buffer(device, u64::from(PITCH * SIDE), D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
            let counted = buffer(device, 256, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
            let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS9::default();
            let known = device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS9,
                (&raw mut options).cast(),
                size_of_val(&options) as u32,
            );
            let mut queries: Option<ID3D12QueryHeap> = None;
            if known.is_ok() && options.MeshShaderPipelineStatsSupported.as_bool() {
                let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_PIPELINE_STATISTICS1, Count: 1, NodeMask: 0 };
                device.CreateQueryHeap(&desc, &mut queries).map_err(err)?;
            }
            // Kept until the fence below: a list does not hold its heaps.
            let (view_heap, sampler_heap) = (views?, samplers?);
            list.SetDescriptorHeaps(&[Some(view_heap.clone()), Some(sampler_heap.clone())]);
            list.SetGraphicsRootSignature(&root);
            list.SetPipelineState(&pso);
            let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
            for u in &shader.user_data {
                if u.root == RootType::Constants {
                    ud[u.index as usize] = counts.get(u.dword as usize).copied().unwrap_or(0);
                }
            }
            list.SetGraphicsRoot32BitConstants(0, ud.len() as u32, ud.as_ptr().cast(), 0);
            // Root views after the two stages' user data; every one reads zeros.
            let views = shader.root_cbvs.iter().map(|&r| (r, 0)).chain(shader.root_srvs.iter().map(|&r| (r, 1)));
            let views: std::collections::BTreeSet<(u8, u8)> = views.collect();
            for (k, &(_, kind)) in views.iter().enumerate() {
                match kind {
                    0 => list.SetGraphicsRootConstantBufferView(2 + k as u32, zeros.GetGPUVirtualAddress()),
                    _ => list.SetGraphicsRootShaderResourceView(2 + k as u32, zeros.GetGPUVirtualAddress()),
                }
            }
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: SIDE as f32, Height: SIDE as f32, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: SIDE as i32, bottom: SIDE as i32 }]);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.ClearRenderTargetView(rtv, &[1.0; 4], None);
            if let Some(q) = &queries {
                list.BeginQuery(q, D3D12_QUERY_TYPE_PIPELINE_STATISTICS1, 0);
            }
            // (Kept until the fence, as the heaps.)
            let numbers = buffer(device, groups * 4, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            if vertices {
                let mut p = std::ptr::null_mut();
                numbers.Map(0, None, Some(&mut p)).map_err(err)?;
                (0..groups as usize).for_each(|g| p.cast::<u32>().add(g).write(g as u32));
                numbers.Unmap(0, None);
                list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                list.IASetVertexBuffers(0, Some(&[D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: numbers.GetGPUVirtualAddress(),
                    SizeInBytes: groups as u32 * 4,
                    StrideInBytes: 4,
                }]));
                list.DrawInstanced(3 * 128, groups as u32, 0, 0);
            } else {
                list.DispatchMesh(groups as u32, 1, 1);
            }
            if let Some(q) = &queries {
                list.EndQuery(q, D3D12_QUERY_TYPE_PIPELINE_STATISTICS1, 0);
                list.ResolveQueryData(q, D3D12_QUERY_TYPE_PIPELINE_STATISTICS1, 0, 1, &counted, 0);
            }
            list.ResourceBarrier(&[transition(&target, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            // (borrowed pointers the locations never release)
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&target),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&back),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                            Width: SIDE,
                            Height: SIDE,
                            Depth: 1,
                            RowPitch: PITCH,
                        },
                    },
                },
            };
            list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            list.Close().map_err(err)?;
            queue.ExecuteCommandLists(&[Some(list.cast().map_err(err)?)]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(err)?;
            queue.Signal(&fence, 1).map_err(err)?;
            let start = std::time::Instant::now();
            while fence.GetCompletedValue() < 1 {
                if let Err(e) = device.GetDeviceRemovedReason() {
                    return Err(format!("device removed: {e}"));
                }
                if start.elapsed().as_secs() > 60 {
                    return Err("the draw did not complete".to_owned());
                }
                std::thread::yield_now();
            }
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).map_err(err)?;
            let red = std::slice::from_raw_parts(p.cast::<[u32; 4]>(), (SIDE * SIDE) as usize).iter().map(|t| t[0]).collect();
            back.Unmap(0, None);
            let mut primitives = None;
            if queries.is_some() {
                counted.Map(0, None, Some(&mut p)).map_err(err)?;
                primitives = Some((*p.cast::<D3D12_QUERY_DATA_PIPELINE_STATISTICS1>()).MSPrimitives);
                counted.Unmap(0, None);
            }
            Ok((red, primitives))
        }
    }
}
