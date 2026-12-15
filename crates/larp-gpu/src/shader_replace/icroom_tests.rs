//! CGBJ C3NORT icroom (switch bit 9 `roomb58e`; `docs/topics/ray-tracing-off.md` "The irradiance cache's rooms"):
//! `shaders/replace-nort/icroom.hlsli` on the card (the camera's room, the walk through the room's cells, the count
//! per cache entry and its take; the light bit 14 gives 3592's rays (r86-r87 also bit 10's, removed in r88): the met cell's light, else the room's, and the
//! title's light-form word as CS_IrradianceCache_Shade decodes it), and the files that use it read the switch's word only
//! when they count.

use super::{IC_ROOM_AT, NORT_FLAGS_AT, STATE_BYTES};
use crate::ported::testcard::{Card, word};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use windows::Win32::Graphics::Direct3D12::*;

fn set() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort")
}

/// A compute program compiled as the build compiles the set (dxc 1.10's flags; `LARP_COUNTS` with `counts`), and its
/// listing.
fn compile(source: &str, counts: bool) -> (Vec<u8>, String) {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let exe = std::env::current_exe().expect("the test's path");
    let dir = exe.parent().expect("its folder").join(format!("c3nort-icroom-test-{}-{}", std::process::id(), MADE.fetch_add(1, Relaxed)));
    std::fs::create_dir_all(&dir).expect("made");
    let (from, to) = (dir.join("icroom.hlsl"), dir.join("icroom.dxil"));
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

/// roomcells.hlsli `rc_key` and `rc_place` (try `i`).
fn key(room: u32, c: [i32; 3]) -> u32 {
    0x8000_0000 | (room << 14) | ((c[0] as u32 & 31) << 9) | ((c[1] as u32 & 31) << 4) | (c[2] as u32 & 15)
}

fn place(key: u32, i: u32) -> u32 {
    0x11c0 + 64 * (((key.wrapping_mul(0x9e37_79b1) >> 20) + i) & 4095)
}

fn put(data: *mut u8, at: u32, value: u32) {
    // SAFETY: the caller's mapped buffer holds STATE_BYTES; every `at` lies inside.
    unsafe { data.add(at as usize).cast::<u32>().write_volatile(value) }
}

/// A cell of `room` at the world's cell `c` whose word at +16 is `steps | sides << 4`, where `rc_find` looks for it; its
/// byte.
fn cell(data: *mut u8, room: u32, c: [i32; 3], steps: u32, sides: u32) -> u32 {
    let k = key(room, c);
    let at = (0..8).map(|i| place(k, i)).find(|&at| word(data, at as usize / 4) == 0).expect("a free place");
    put(data, at, k);
    put(data, at + 16, steps | (sides << 4));
    at
}

/// A half's value (normal numbers and 0: what the tests store).
fn half(h: u32) -> f32 {
    let (e, m) = ((h >> 10) & 31, h & 1023);
    let v = if e == 0 { 0.0 } else { (1.0 + m as f32 / 1024.0) * 2f32.powi(e as i32 - 15) };
    if h & 0x8000 != 0 { -v } else { v }
}

/// The title's light-form record word as CS_IrradianceCache_Shade a53a7977fe762268 decodes it: f16 of 0x7fe0 & (w >> 17),
/// (w >> 7), (w << 3).
fn light_form(w: u32) -> [f32; 3] {
    [half(0x7fe0 & (w >> 17)), half(0x7fe0 & (w >> 7)), half(0x7fe0 & (w << 3))]
}

const PROGRAM: &str = r#"
RWByteAddressBuffer state : register(u0, space0);
RWByteAddressBuffer out_words : register(u1, space0);
cbuffer c : register(b0, space0) { uint mode; };
#define ICR_BUFFER state
#include "icroom.hlsli"
[numthreads(64, 1, 1)]
void main(uint i : SV_GroupIndex)
{
    if (mode == 0u)
    {
        uint room = icr_room();
        float3 d = (i < 32u) ? float3(1.0f, 0.0f, 0.0f) : ((i < 48u) ? float3(-1.0f, 0.0f, 0.0f) : float3(0.0f, 0.0f, 1.0f));
        float t = 0.0f;
        uint at = 0u;
        bool met = (room != 0u) && icr_meets(room, float3(0.5f, 0.5f, 0.5f), d, 0.0f, t, at);
        if (met)
        {
            icr_add(5u);
        }
        out_words.Store(4u * i, met ? asuint(t) : 0xffffffffu);
        if (i == 0u)
        {
            out_words.Store(256u, room);
        }
    }
    else if (mode == 2u)
    {
        uint room = icr_room();
        float t = 0.0f;
        uint at = 0u;
        bool met = (room != 0u) && icr_meets(room, float3(0.5f, 0.5f, 0.5f), float3(1.0f, 0.0f, 0.0f), 0.0f, t, at);
        float3 l = float3(0.0f, 0.0f, 0.0f);
        bool lit = met && icr_light(at, 5u, room, i == 1u, l);
        if (i == 1u)
        {
            out_words.Store4(320u, uint4(lit ? 1u : 0u, asuint(l)));      // r94: with switch bit 7 (daycells)
        }
        if (i == 0u)
        {
            out_words.Store4(272u, uint4(met ? 1u : 0u, lit ? 1u : 0u, at, icr_word(l)));
            out_words.Store3(288u, asuint(l));
        }
        // r87: the walk from 1, 2 and 3 m along the ray (icr_meets' `from`; r87's bit 10, removed in r88, walked from 1.25 m).
        if (i < 3u)
        {
            float tf = 0.0f;
            uint af = 0u;
            bool mf = (room != 0u) && icr_meets(room, float3(0.5f, 0.5f, 0.5f), float3(1.0f, 0.0f, 0.0f), float(i + 1u), tf, af);
            out_words.Store(304u + 4u * i, mf ? asuint(tf) : 0xffffffffu);
        }
    }
    else
    {
        if (i == 0u)
        {
            out_words.Store(260u, icr_take(5u));
        }
        if (i == 1u)
        {
            out_words.Store(264u, icr_take(ICR_PROBES));
        }
    }
}
"#;

/// The camera's room 0x123 (stored, an interior): of 64 rays from (0.5, 0.5, 0.5), the 32 along +x meet the room's
/// cell 2 m on (a lit cell with a side facing -x) at t 1.5 and count for entry 5 (the high half of its word; entry 4's
/// low half keeps its 7); the 16 along -x pass a cell facing them that has no light, the 16 along +z a lit cell
/// facing +x, the cell of another room is not looked at. The take gives 32 and empties the half; an entry past the
/// cache gives 0. With the camera's word not an interior's, or naming a region mark (0x1ffe), the room is 0 and no ray
/// counts.
#[test]
fn icroom_walks_the_room_s_cells_counts_and_takes() {
    let mut card = Card::new();
    let device = card.device.clone();
    let view = |register: u32| D3D12_ROOT_PARAMETER1 {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: register, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let params = [
        D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 1 } },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        view(0),
        view(1),
    ];
    let (root, _) = crate::pipeline::host::root_signature(&device, &params, &[], true).expect("a root signature");
    let (code, _) = compile(PROGRAM, true);
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: a borrowed pointer the description never releases.
        pRootSignature: unsafe { std::mem::transmute_copy(&root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    // SAFETY: a live description.
    let pso: ID3D12PipelineState = unsafe { device.CreateComputePipelineState(&desc) }.expect("a pipeline");
    let state = card.shared(u64::from(STATE_BYTES));
    let out = card.shared(4096);
    let room = 0x123;
    let lit_at = cell(state.1, room, [2, 0, 0], 1, 2);
    cell(state.1, room, [-2, 0, 0], 0, 1);
    cell(state.1, room, [0, 0, 2], 3, 1);
    cell(state.1, 0x124, [1, 0, 0], 1, 2);
    put(state.1, IC_ROOM_AT + 8, 7);
    let mut run = |mode: u32| {
        // SAFETY: an open list; the buffers and the pipeline live until it ran.
        unsafe {
            let l = &card.list;
            l.SetComputeRootSignature(&root);
            l.SetPipelineState(&pso);
            l.SetComputeRoot32BitConstant(0, mode, 0);
            l.SetComputeRootUnorderedAccessView(1, state.2);
            l.SetComputeRootUnorderedAccessView(2, out.2);
            l.Dispatch(1, 1, 1);
        }
        card.run();
    };
    let rays = |out: *mut u8| (0..64).map(|i| word(out, i)).collect::<Vec<u32>>();
    put(state.1, 0x1f8, 0xc000_0000 | room);
    run(0);
    let mut want = vec![1.5f32.to_bits(); 32];
    want.extend([u32::MAX; 32]);
    assert_eq!((rays(out.1), word(out.1, 64)), (want, room));
    assert_eq!(word(state.1, (IC_ROOM_AT / 4 + 2) as usize), 7 | (32 << 16), "entry 5: the high half; entry 4 kept");
    run(1);
    assert_eq!((word(out.1, 65), word(out.1, 66)), (32, 0));
    assert_eq!(word(state.1, (IC_ROOM_AT / 4 + 2) as usize), 7, "taken: the half emptied, the other kept");
    for camera in [0x8000_0123u32, 0xc000_1ffe, 0xc000_1ffd, 0xc000_0000] {
        put(state.1, 0x1f8, camera);
        run(0);
        assert_eq!((rays(out.1), word(out.1, 64)), (vec![u32::MAX; 64], 0), "camera word {camera:#x}");
    }
    assert_eq!(word(state.1, (IC_ROOM_AT / 4 + 2) as usize), 7);
    // r86 (switch bit 10): the cell the +x ray meets, day (0.5, 0.25, 1) and lamp (0.125, 0, 2) in halves; the outside's
    // light 4 in the head's turn of frame 5 (odd: +16): day x 4 + lamp = (2.125, 1, 6), every one a half's 10 top bits,
    // so the light-form word gives it back as a53a decodes it. Without the cell's light the room's mean (6 cells); with
    // 5 cells, or without the outside's light, none.
    put(state.1, 0x1f8, 0xc000_0000 | room);
    put(state.1, 0x1190, 4.0f32.to_bits());
    put(state.1, lit_at + 4, 0x3400_3800);
    put(state.1, lit_at + 8, 0x3000_3c00);
    put(state.1, lit_at + 12, 0x4000_0000);
    let lit = |out: *mut u8| {
        let l = [word(out, 72), word(out, 73), word(out, 74)].map(f32::from_bits);
        (word(out, 68), word(out, 69), word(out, 70), l, light_form(word(out, 71)))
    };
    run(2);
    assert_eq!(lit(out.1), (1, 1, lit_at, [2.125, 1.0, 6.0], [2.125, 1.0, 6.0]));
    // r87: from 1 m the walk enters the lit cell (x 2-3) at 1.5 as from 0; from 2 m it starts in it (t 2); from 3 m it
    // has passed it and meets none.
    assert_eq!([word(out.1, 76), word(out.1, 77), word(out.1, 78)], [1.5f32.to_bits(), 2.0f32.to_bits(), u32::MAX]);
    assert_eq!(word(out.1, 71), 1 | (0x230 << 2) | (0x1e0 << 12) | (0x202 << 22), "R bits 22-31, G 12-21, B 2-11, bit 0");
    // r94 (switch bit 7, daycells): the outside at 1024 (fully day), the cell's lamp part alone (0.125, 0, 2): without the mark
    // of a cell lit by day (r97: by the settled day, the camera inside: bit 30, not 29) it gives the room's mean (0.5, 1, 2);
    // with the mark, or where the room has no light of its own,
    // its own; at 4 (night) and without the bit (above) its own too. Half way from 300 to 900 (in logarithms) half of each.
    let day = |out: *mut u8| (word(out, 80), [word(out, 81), word(out, 82), word(out, 83)].map(f32::from_bits));
    let own = [0.125, 0.0, 2.0];
    let slot = 0xe00 + 16 * (room & 31);
    put(state.1, lit_at + 4, 0);
    put(state.1, lit_at + 8, 0x3000_0000);
    put(state.1, slot + 4, 0x3c00_3800);
    put(state.1, slot + 8, 0x4000);
    for (what, outside, mark, cells, want) in [
        ("by day", 1024.0f32, 0u32, 6u32, [0.5, 1.0, 2.0]),
        ("lit by day, not settled or from outside", 1024.0, 0x2000_0000, 6, [0.5, 1.0, 2.0]),
        ("marked", 1024.0, 0x6000_0000, 6, own),
        ("a room of 5 cells", 1024.0, 0, 5, own),
        ("at night", 4.0, 0, 6, own),
        ("half way", (300.0f32 * 900.0).sqrt(), 0, 6, [0.3125, 0.5, 2.0]),
    ] {
        put(state.1, 0x1190, outside.to_bits());
        put(state.1, lit_at + 20, mark);
        put(state.1, slot, room | (cells << 13));
        run(2);
        let (lit7, l) = day(out.1);
        assert!(lit7 == 1 && (0..3).all(|k| (l[k] - want[k]).abs() < 1e-3), "{what}: {lit7} {l:?} for {want:?}");
        assert_eq!(lit(out.1).3, own, "{what}: without the bit the cell's own");
    }
    put(state.1, lit_at + 20, 0);
    put(state.1, slot, 0);
    put(state.1, 0x1190, 4.0f32.to_bits());
    for (at, value) in [(4, 0), (8, 0), (12, 0)] {
        put(state.1, lit_at + at, value);
    }
    let mean = 0xe00 + 16 * (room & 31);
    put(state.1, mean, room | (6 << 13));
    put(state.1, mean + 4, 0x3c00_3800);
    put(state.1, mean + 8, 0x4000);
    run(2);
    assert_eq!(lit(out.1), (1, 1, lit_at, [0.5, 1.0, 2.0], [0.5, 1.0, 2.0]), "the room's mean");
    put(state.1, mean, room | (5 << 13));
    run(2);
    assert_eq!(lit(out.1).1, 0, "a room of 5 cells has no light of its own");
    put(state.1, mean, room | (6 << 13));
    put(state.1, 0x1190, 0);
    run(2);
    assert_eq!(lit(out.1).1, 0, "no outside's light yet");
    drop((pso, root));
}

/// r86: icroom.hlsli reads the outside's light and the rooms' lights where roomcells.hlsli keeps them; b58e, 3592 and
/// the two shade passes stand where the icrad finder put them (docs/topics/ray-tracing-off.md "The irradiance cache's
/// rooms"): b58e's and 3592's rays given the room's light stay misses with the light form's bytes and the room in bytes
/// 4-5, and a53a and 2fe0 take its halves as the result in place of the outside's light x 0, each in the result's order.
#[test]
fn icroom_room_light_stands_where_the_finder_put_it() {
    let read = |name: &str| std::fs::read_to_string(set().join(name)).expect("the file");
    let figure = |text: &str, name: &str| {
        let t = text.split(&format!("#define {name} ")).nth(1).expect(name).split_whitespace().next().expect(name).to_owned();
        let digits = t.trim_end_matches('u').to_owned();
        digits.strip_prefix("0x").map_or_else(|| digits.parse::<u32>(), |h| u32::from_str_radix(h, 16)).expect(name)
    };
    let (ic, rc) = (read("icroom.hlsli"), read("roomcells.hlsli"));
    for (a, b) in [
        ("ICR_HEAD_AT", "RC_HEAD_AT"),
        ("ICR_ROOMS_AT", "RC_ROOM_AT"),
        ("ICR_FEW_CELLS", "RC_FEW"),
        ("ICR_DAYGATE_ACC_AT", "NORT_DAYGATE_ACC_AT"),
        ("ICR_LIT_INSIDE", "RC_LIT_INSIDE"),
    ] {
        assert_eq!(figure(&ic, a), figure(&rc, b), "{a} is roomcells.hlsli's {b}");
    }
    // r94: the share of a cell never lit by day, the same text with this file's names.
    let share = |text: &str, name: &str| {
        let at = text.find(&format!("float {name}(float sky)")).unwrap_or_else(|| panic!("{name}"));
        text[at..at + text[at..].find("\n}\n").expect("its end")].to_owned()
    };
    let theirs = share(&rc, "rc_unlearnt_share").replace("rc_unlearnt_share", "icr_unlearnt_share").replace("RC_DAY_", "ICR_DAY_");
    assert_eq!(theirs, share(&ic, "icr_unlearnt_share"));
    // b957's gate_over counts at b48d's gate. r88: r87's bit 10 (its walk from ICR_FROM) is removed, b58e's rays stay
    // the title's misses and cascade hits.
    let said = |text: &str, name: &str| text.split(&format!("#define {name} ")).nth(1).expect(name).split_whitespace().next().expect(name).to_owned();
    assert_eq!(said(&ic, "ICR_DAYGATE_L0"), said(&rc, "NORT_DAYGATE_L0"));
    assert_eq!((said(&ic, "ICR_DAY_SEEN"), said(&ic, "ICR_DAY_ASKED")), (said(&rc, "RC_DAY_SEEN"), said(&rc, "RC_DAY_ASKED")));
    assert!(!ic.contains("ICR_FROM"));
    let b58e = read("b58eb3ca6ee46427.compute.hlsl");
    for s in [
        "if (icr_meets(icr_r, icm_o + icr_origin, icm_d, 0.0f, icr_t, icr_at))",
        "if (_4626 && icm_h.kind != 0u)",
        "if (icm_h.kind != 0u) _5535 = asuint(icm_h.t);",
        "bool hit = m && icm_h.kind != 0u;",
    ] {
        assert!(b58e.contains(s), "b58e: {s}");
    }
    assert!(!b58e.contains("ROOMHITB58E") && !b58e.contains("kind = 4u"), "r85's bit 12 is removed");
    assert!(!b58e.contains("ROOMLIGHTB58E") && !b58e.contains("icr_lit") && !b58e.contains("icr_light"), "r88: bit 10 is removed");
    let p3592 = read("3592426e3e9142d8.compute.hlsl");
    for s in [
        "if ((ipr_cam != 0u) && nort_flag(NORT_FLAG_CLOSEDPRIMARY))",
        "ipl_open = ipr_goes_out(ipr_cam, icm_o, icm_d, ipl_end);",
        "ipl_tagged = ipr_mine != 0u;",
        "if (!ipl_open && icr_light(ipl_met ? ipl_at : 0u, ipl_frame, ipr_cam, ipl_daycells, ipl_l))",
        "bool ipl_daycells = nort_flag(NORT_FLAG_DAYCELLS);",
        "bool icm_act = _5375 && icm_h.kind != 0u && !ipl;",
        "if (icm_h.kind != 0u && !ipl) _6281 = asuint(icm_h.t);",
        "icm_b4 = ipr_cam & 63u;",
    ] {
        assert!(p3592.contains(s), "3592: {s}");
    }
    // r90: r88's bit 12 (ownopening) is removed, its words 14 and 23 fb35's (iproom_tests.rs).
    let ip = read("iproom.hlsli");
    for gone in ["ipl_owned", "ipr_first_out", "ipr_open_share", "OWNOPENING", "icm_count(14u", "icm_count(23u", "IPR_OPEN_"] {
        assert!(!p3592.contains(gone) && !ip.contains(gone), "{gone}");
    }
    assert!(!set().join("a53a7977fe762268.compute.hlsl").exists(), "r88: a53a's replacement (bit 10) is removed");
    let p2fe0 = read("2fe078146e7045ff.compute.hlsl");
    for s in [
        "p2fe_lit = nort_flag(NORT_FLAG_CLOSEDPRIMARY) && (_794 != 0u) && !(10000.0f > _1035);",
        "_50745 = asuint(f16tof32(32736u & (_815 >> 17u)));",
        "_50746 = asuint(f16tof32(32736u & (_796 >> 7u)));",
        "_50744 = asuint(f16tof32(32736u & (_788 << 3u)));",
        "uint((!p2fe_lit) && (0.25f < mad(",
    ] {
        assert!(p2fe0.contains(s), "2fe0: {s}");
    }
}

/// b58eb3ca6ee46427 and efc24eb5fd16cf7a read the switch's word (flags.hlsli, `NORT_FLAGS_AT`) in their counting
/// builds (the only ones the build makes, their `.inputs` having a `counts` line); without `LARP_COUNTS` neither reads it
/// nor the camera's word, and efc2 adds nothing (no atomics): the translation alone. r86: the shade pass
/// 2fe078146e7045ff reads the switch's word (not the camera's) and adds only when counting (r88: a53a's is removed).
#[test]
fn icroom_files_read_the_switch_only_when_they_count() {
    let flags = format!("i32 {NORT_FLAGS_AT}, i32 undef");
    let camera = "i32 504, i32 undef";
    {
        let hash = "2fe078146e7045ff";
        let source = std::fs::read_to_string(set().join(format!("{hash}.compute.hlsl"))).expect("the file");
        let (_, counting) = compile(&source, true);
        let (_, plain) = compile(&source, false);
        assert!(counting.contains(&flags) && counting.contains("atomicBinOp"), "{hash}: the counting build reads the word and counts");
        assert!(!plain.contains(&flags) && !plain.contains(camera), "{hash}: the build without counts reads neither");
    }
    for hash in ["b58eb3ca6ee46427", "efc24eb5fd16cf7a"] {
        let source = std::fs::read_to_string(set().join(format!("{hash}.compute.hlsl"))).expect("the file");
        let (_, counting) = compile(&source, true);
        let (_, plain) = compile(&source, false);
        assert!(counting.contains(&flags) && counting.contains(camera), "{hash}: the counting build reads the word and the camera's");
        assert!(!plain.contains(&flags) && !plain.contains(camera), "{hash}: the build without counts reads neither");
        if hash.starts_with("efc2") {
            assert!(counting.contains("atomicBinOp") && !plain.contains("atomicBinOp"), "{hash}: the take and the count only when counting");
        }
    }
}
