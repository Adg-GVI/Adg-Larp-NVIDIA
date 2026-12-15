//! CGBJ C3NORT r85 iproom (switch bit 13 `roomprimary`; `docs/topics/ray-tracing-off.md` "The primary probes' rooms"):
//! `shaders/replace-nort/iproom.hlsli` on the card (whether a probe lies beyond an opening, the region per primary entry
//! and its take), its copy of openings.hlsli's crossing test and its state's place; r90: the regions stay with their
//! probes over frames that number the entries anew, and 3592 and fb35 use one index; r85's bits 10-12 removed (r86), by
//! their text; and the files that read the switch read it only when they count.

use super::{IC_ROOM_AT, PRIMARY_ROOM_AT, STATE_BYTES};
use crate::openings::{Opening, pack};
use crate::ported::testcard::{Card, word};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use windows::Win32::Graphics::Direct3D12::*;

fn set() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace-nort")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(set().join(name)).expect(name)
}

/// A compute program compiled as the build compiles the set (dxc 1.10's flags; `LARP_COUNTS` with `counts`), and its
/// listing.
fn compile(source: &str, counts: bool) -> (Vec<u8>, String) {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let exe = std::env::current_exe().expect("the test's path");
    let dir = exe.parent().expect("its folder").join(format!("c3nort-iproom-test-{}-{}", std::process::id(), MADE.fetch_add(1, Relaxed)));
    std::fs::create_dir_all(&dir).expect("made");
    let (from, to) = (dir.join("iproom.hlsl"), dir.join("iproom.dxil"));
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

/// A figure `#define <name> <figure>` of `text`.
fn figure(text: &str, name: &str) -> u32 {
    let t = text.split(&format!("#define {name} ")).nth(1).expect(name).split_whitespace().next().expect(name);
    let digits = t.trim_end_matches('u');
    digits.strip_prefix("0x").map_or_else(|| digits.parse(), |h| u32::from_str_radix(h, 16)).expect(name)
}

const PROGRAM: &str = r#"
RWByteAddressBuffer state : register(u0, space0);
RWByteAddressBuffer out_words : register(u1, space0);
ByteAddressBuffer nort_openings : register(t0, space0);
cbuffer c : register(b0, space0) { uint mode; };
#define IPR_BUFFER state
#include "iproom.hlsli"
[numthreads(8, 1, 1)]
void main(uint i : SV_GroupIndex, uint place : SV_DispatchThreadID)
{
    uint op = mode & 255u;
    uint frame = (mode >> 8u) & 255u;
    bool by_old = ((mode >> 16u) & 1u) != 0u;       // 3592 as r85-r89 (switch bit 12)
    if (op == 0u)
    {
        // The probes (camera-relative) and the camera's room each lane asks for.
        float3 p = float3(5.0f, 0.0f, 0.0f);
        uint camera = 0x1a3u;
        if (i == 1u) { p = float3(3.3f, 0.0f, 0.0f); }
        if (i == 2u) { p = float3(5.0f, 3.0f, 0.0f); }
        if (i == 3u) { p = float3(-5.0f, 0.0f, 0.0f); }
        if (i == 4u) { camera = 0x2a3u; }
        if (i == 5u) { camera = 0u; }
        if (i == 6u) { p = float3(2.0f, 0.0f, 0.0f); }
        out_words.Store(4u * i, ipr_beyond(camera, p) ? 1u : 0u);
        if (i == 0u) { ipr_put(5u, 0x1a3u); }
        if (i == 1u) { ipr_put(IPR_PROBES, 7u); }
        if (i == 2u) { ipr_put(7u, 0x1fffu); }
    }
    else if (op == 1u)
    {
        if (i == 0u) { ipr_put(5u, 0u); }
    }
    else if (op == 3u)
    {
        // A frame of 64 cells ("places"): CS_Primary_UpdateVirtualTable 715da27a0501263f's word (a new index, bits 0-16, the
        // region of the cell's last word, bits 17-28), then 3592's put of the place's region.
        uint at = 2048u + 4u * place;
        uint last = out_words.Load(at);
        uint index = (place * (4u * frame + 5u) + 11u * frame) & 63u;
        out_words.Store(at, index | (last & 0x1ffe0000u));
        ipr_put(by_old ? (last & 131071u) : index, (place < 32u) ? 0x1a3u : 0u);
    }
    else if (op == 4u)
    {
        // Then fb35: the region taken by the new index, the word stored; counted where it is another than the one
        // carried (tag_turned) and where it is not the place's.
        uint at = 2048u + 4u * place;
        uint word = out_words.Load(at);
        uint w = ipr_take(word & 131071u);
        uint region = ((w & IPR_SET) != 0u) ? (w & 4095u) : 0u;
        uint o;
        if (region != ((word >> 17u) & 4095u)) { out_words.InterlockedAdd(3072u, 1u, o); }
        if (region != ((place < 32u) ? 0x1a3u : 0u)) { out_words.InterlockedAdd(3076u, 1u, o); }
        out_words.Store(at, (word & 131071u) | (region << 17u));
    }
    else
    {
        if (i == 0u) { out_words.Store(256u, ipr_take(5u)); }
        if (i == 1u) { out_words.Store(260u, ipr_take(4u)); }
        if (i == 2u) { out_words.Store(264u, ipr_take(7u)); }
        if (i == 3u) { out_words.Store(268u, ipr_take(IPR_PROBES)); }
    }
}
"#;

fn put(data: *mut u8, at: u32, value: u32) {
    // SAFETY: the caller's mapped buffer holds STATE_BYTES; every `at` lies inside.
    unsafe { data.add(at as usize).cast::<u32>().write_volatile(value) }
}

/// One opening of room 0x1a3 in the plane x = 3 (y -1..1, z -0.5..0.5, out along +x). Beyond it: a probe at x 5 on
/// the axis (the camera's segment goes out through it, 2 m past the plane), not one 0.3 m past the plane (IPR_NEAR 0.5),
/// not one whose segment passes beside the opening (y 1.8 at the plane), not one behind the camera, not one before the
/// plane; with the camera in another interior (0x2a3: another group of 32) none; with no camera room (0) any opening.
/// The put gives entry 5 the high half of word 2 (0x8000 | the room; entry 4's low half kept), an entry past the table
/// nothing, a region its low 12 bits; a second put replaces the first; the take gives the half and empties it.
/// r90 (the glass's flashing, c3nortpf2a): the title numbers the virtual table's entries anew each frame. 8 frames of 64
/// probes that stay, half of them in the camera's room, each frame's indices another order: put by the frame's own index
/// (the gather list's .y) every probe has its region in every frame, and only the first frame turns any; put by the last
/// frame's index, as r85-r89 did, the regions land on other probes frame after frame (the fault, seen here in the include's
/// own put and take; the run's counter is tag_turned).
#[test]
fn iproom_finds_probes_beyond_an_opening_puts_and_takes() {
    let mut card = Card::new();
    let device = card.device.clone();
    let descriptor = |kind, register: u32| D3D12_ROOT_PARAMETER1 {
        ParameterType: kind,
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
        descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 1),
        descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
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
    let openings = card.shared(4096);
    let window = Opening { corner: [3.0, -1.0, -0.5], edges: [[0.0, 2.0, 0.0], [0.0, 0.0, 1.0]], room: 0x1a3, place: 0, tag: 1 };
    let bytes = pack(&[window], [0.0; 3]);
    // SAFETY: the mapped buffer holds 4096 bytes, the packed list fewer.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), openings.1, bytes.len().min(4096)) };
    put(state.1, PRIMARY_ROOM_AT + 8, 0x1234);
    let mut run = |mode: u32| {
        // SAFETY: an open list; the buffers and the pipeline live until it ran.
        unsafe {
            let l = &card.list;
            l.SetComputeRootSignature(&root);
            l.SetPipelineState(&pso);
            l.SetComputeRoot32BitConstant(0, mode, 0);
            l.SetComputeRootUnorderedAccessView(1, state.2);
            l.SetComputeRootUnorderedAccessView(2, out.2);
            l.SetComputeRootShaderResourceView(3, openings.2);
            l.Dispatch(if mode & 255 < 3 { 1 } else { 8 }, 1, 1);
        }
        card.run();
    };
    run(0);
    let beyond: Vec<u32> = (0..7).map(|i| word(out.1, i)).collect();
    assert_eq!(beyond, [1, 0, 0, 0, 0, 1, 0], "x 5 / 0.3 past / beside / behind / another interior / any / before");
    let at = (PRIMARY_ROOM_AT / 4 + 2) as usize;
    assert_eq!(word(state.1, at), 0x1234 | (0x81a3 << 16), "entry 5: the high half; entry 4's kept");
    assert_eq!(word(state.1, at + 1) >> 16, 0x8fff, "entry 7: the region's 12 bits");
    run(1);
    assert_eq!(word(state.1, at), 0x1234 | (0x8000 << 16), "a second put replaces the first");
    run(2);
    assert_eq!((word(out.1, 64), word(out.1, 65), word(out.1, 66), word(out.1, 67)), (0x8000, 0x1234, 0x8fff, 0));
    assert_eq!((word(state.1, at), word(state.1, at + 1)), (0, 0), "taken: emptied");
    // Nothing past the irradiance cache's rooms was touched but the primary rooms' words.
    assert_eq!(word(state.1, (IC_ROOM_AT / 4) as usize + 2), 0);
    // r90: 8 frames, by the frame's own index and by the last frame's; (turned, wrong) of each frame.
    let mut frames = |by_old: u32| -> Vec<(u32, u32)> {
        for k in 0..64 {
            put(out.1, 2048 + 4 * k, k);
        }
        (1..=8)
            .map(|frame| {
                put(out.1, 3072, 0);
                put(out.1, 3076, 0);
                for op in [3, 4] {
                    run(op | frame << 8 | by_old << 16);
                }
                (word(out.1, 768), word(out.1, 769))
            })
            .collect()
    };
    let new = frames(0);
    assert_eq!(new[0], (32, 0), "the first frame tags the room's half");
    assert!(new[1..].iter().all(|f| *f == (0, 0)), "by this frame's index nothing turns: {new:?}");
    let old = frames(1);
    assert!(old[1..].iter().all(|f| f.0 >= 8 && f.1 >= 8), "by the last frame's the regions wander: {old:?}");
    drop((pso, root));
}

/// iproom.hlsli's place in the state (shader_replace.rs `PRIMARY_ROOM_AT`, before what stood in the openings, r97), its copy of
/// openings.hlsli's `nort_beyond_opening` (the same text with this file's names) and its figures; fb35's region rule as
/// the title's (the ISA: at least half the rays squared by the GI constants' word, the region's 12 bits at 17).
#[test]
fn iproom_copies_the_openings_crossing_and_sits_before_their_looks() {
    let ip = read("iproom.hlsli");
    let op = read("openings.hlsli");
    assert_eq!(figure(&ip, "IPR_AT"), PRIMARY_ROOM_AT);
    assert_eq!(PRIMARY_ROOM_AT + 2 * figure(&ip, "IPR_PROBES"), super::LOOK_AT);
    assert_eq!(figure(&ip, "IPR_PROBES"), 1 << 17, "the virtual table's 17-bit entry index");
    assert_eq!(figure(&ip, "IPR_OPENINGS"), figure(&op, "NORT_OPENINGS"));
    for file in ["06bb6e728c7c99bf.compute.hlsl", "b48d48f8304e5bd3.compute.hlsl"] {
        assert!(read(file).contains("#define NORT_PORTAL_NEAR 0.5f"), "{file}");
    }
    assert!(ip.contains("#define IPR_NEAR 0.5f"));
    let start = op.find("bool nort_beyond_opening(uint camera, float3 p)\n").expect("the original");
    let end = op[start..].find("\n}\n").expect("its end") + start + 3;
    let copy = op[start..end]
        .replace("nort_beyond_opening", "ipr_beyond")
        .replace("NORT_OPENINGS", "IPR_OPENINGS")
        .replace("NORT_PORTAL_NEAR", "IPR_NEAR");
    assert!(ip.contains(&copy), "iproom.hlsli's ipr_beyond is openings.hlsli's nort_beyond_opening");
    let fb35 = read("fb351395fc26d2d8.compute.hlsl");
    assert!(fb35.contains("uint _282 = (_98 & 131071u) | (((_198 >> 1u) <= fb35_hits) ? (536739840u & (fb35_nearest << 17u)) : 0u);"));
    assert!(fb35.contains("_282 = (_98 & 131071u) | (536739840u & (ipr_w << 17u));"));
    assert!(fb35.contains("if (ipr_on && !((_198 >> 1u) <= fb35_hits) && ((ipr_w & IPR_SET) != 0u) && ((ipr_w & 4095u) != 0u))"));
    let p3592 = read("3592426e3e9142d8.compute.hlsl");
    // r90: one index. Both read the same list (table 5 +0x0) and use its .y: the put stands at once behind its read. r95:
    // the put by last frame's word (_859; switch bit 12 oldprobe, for the run that pinned it) is gone.
    for s in [
        "uint slot_5_0 = asuint(asfloat(table_lists.Load<uint>((_100 >> 5u) << 2u)));",
        "Buffer<float4> buf_5_0 = heap_Buffer_float4(hslot_5_0);",
        "float4 _274 = buf_5_0.Load(",
        "uint _492 = asuint(_274.y);",
        "ipr_mine = ipr_beyond(ipr_cam, float3(_470, _472, _474)) ? 0u : ipr_cam;",
    ] {
        assert!(p3592.contains(s), "3592: {s}");
    }
    assert_eq!(p3592.matches("ipr_put(").count(), 1);
    assert!(!p3592.contains("ipr_old") && !p3592.contains("NORT_FLAG_OLDPROBE"));
    let by = |put: &str| {
        let at = p3592.find(put).unwrap_or_else(|| panic!("3592: {put}"));
        p3592[..at].rsplit("if (").next().expect("its condition").to_owned()
    };
    assert!(by("ipr_put(_492 & 131071u, ipr_mine);").starts_with("(_271 == 0u) && WaveIsFirstLane())"));
    assert!(fb35.contains("float4 _94 = heap_Buffer_float4(min(fb35_slot(_54, 0u), 999999u)).Load("));
    assert!(fb35.contains("uint _98 = asuint(_94.y);") && fb35.contains("uint ipr_w = ipr_take(_98 & 131071u);"));
    // fb35's counts, the right sides of 3592's checks first: every entry, the tagged, the turned against the word the
    // new table holds before the stores.
    let places = ["FB35_TAKES_AT, 1ull", "FB35_TAGGED_AT, 1ull", "uint ipr_was = ", "FB35_TURNED_AT, 1ull", "uint _307;"]
        .map(|s| fb35.find(s).unwrap_or_else(|| panic!("fb35: {s}")));
    assert!(places.is_sorted(), "fb35's order: {places:?}");
    assert!(fb35.contains("#define FB35_TURNED_AT (0x640u + 8u * 14u)") && fb35.contains("#define FB35_TAKES_AT (0x640u + 8u * 23u)"));
    assert!(p3592.contains("larp_counts.InterlockedAdd64(B3592_COUNTS_AT + 8u * 2u, 1ull, ipr_o);   // primary_walked"));
}

/// r86: r85's other bits are removed (34fb's young pixel, bit 10; efc2's lower threshold, bit 11; b58e's room hit,
/// bit 12): efc2 tags an entry where more than ICR_MORE of its rays met the room, 34fb's young site is bit 2's alone, and
/// the bits' names are r86's (r88: 10 taken by placedgate; r95: 12 by seenday). A record's bytes 4-5 carry a region as
/// the shade passes read it ((byte 5 << 6) & 0x1fc0 | byte 4 & 63), for bit 14's rays in 3592 (r88: b58e's bit 10 is
/// removed, its bytes 4-5 the translation's 0).
#[test]
fn r85_bits_10_to_12_are_removed() {
    let ic = read("icroom.hlsli");
    assert_eq!(figure(&ic, "ICR_MORE"), 31);
    assert!(!ic.contains("ICR_FEW "), "no ICR_FEW");
    let efc2 = read("efc24eb5fd16cf7a.compute.hlsl");
    assert!(efc2.contains("(icr_n > ICR_MORE)") && !efc2.contains("icr_few") && !efc2.contains("EFC2_ROOM_FEW_AT"));
    let b58e = read("b58eb3ca6ee46427.compute.hlsl");
    let p3592 = read("3592426e3e9142d8.compute.hlsl");
    assert!(p3592.contains("icm_b4 = ipr_cam & 63u;") && !b58e.contains("icm_b4") && !b58e.contains("icr_lit"));
    for r in [0x1a3u32, 0x20, 0x3f, 0x40, 0xfe1, 0x1fff, 1] {
        let (b4, b5) = (r & 63, (r >> 6) & 127);
        assert_eq!(((b5 << 6) & 0x1fc0) | (b4 & 63), r, "the shade's region of {r:#x}");
    }
    assert!(!b58e.contains("icr_hit") && !b58e.contains("NORT_FLAG_ROOMHITB58E"));
    let resolve = read("34fb51b8a0312e82.compute.hlsl");
    assert!(resolve.contains("if (nort_flag(2u))") && !resolve.contains("NORT_FLAG_YOUNG34FB"));
    let flags = read("flags.hlsli");
    for (name, bit) in [("PLACEDGATE", 10), ("NODAYB48D", 11), ("SEENDAY", 12), ("CLOSEDPRIMARY", 14)] {
        assert_eq!(figure(&flags, &format!("NORT_FLAG_{name}")), bit, "{name}");
    }
    assert!(!flags.contains("YOUNG34FB") && !flags.contains("FEWEFC2") && !flags.contains("ROOMHITB58E"));
    assert!(!flags.contains("NORT_FLAG_ROOMLIGHTB58E") && !flags.contains("NORT_FLAG_SHAREB48D"), "r88's removals");
}

/// 3592426e3e9142d8, fb351395fc26d2d8 and 34fb51b8a0312e82 read the switch's word (flags.hlsli, `NORT_FLAGS_AT`) in their
/// counting builds; without `LARP_COUNTS` none reads it, 3592 nor fb35 the camera's word or the primary rooms' words, and
/// fb35 adds nothing (no atomics): the translation alone.
#[test]
fn iproom_files_read_the_switch_only_when_they_count() {
    let flags = format!("i32 {}, i32 undef", super::NORT_FLAGS_AT);
    let camera = "i32 504, i32 undef";
    for hash in ["3592426e3e9142d8", "fb351395fc26d2d8", "34fb51b8a0312e82"] {
        let source = read(&format!("{hash}.compute.hlsl"));
        let (_, counting) = compile(&source, true);
        let (_, plain) = compile(&source, false);
        assert!(counting.contains(&flags), "{hash}: the counting build reads the word");
        assert!(!plain.contains(&flags), "{hash}: the build without counts does not");
        if hash.starts_with("3592") {
            assert!(counting.contains(camera) && !plain.contains(camera), "{hash}: the camera's word only when counting");
        }
        if hash.starts_with("fb35") {
            assert!(counting.contains("atomicBinOp") && !plain.contains("atomicBinOp"), "{hash}: the take and the count only when counting");
        }
    }
}
