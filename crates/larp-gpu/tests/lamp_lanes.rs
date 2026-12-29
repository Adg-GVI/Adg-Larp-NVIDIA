//! C3LIGHT (`docs/topics/lamp-shadows.md` "The lanes of one wave"): the lamps' shadow traces whose lanes tell each other their
//! depths and their tile's place meet before they read them. On the console a group is one wave and its lanes run in step.

use std::path::Path;

const MEET: &str = "GroupMemoryBarrierWithGroupSync(); // C3LIGHT";

fn text(set: &str, hash: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join(set).join(format!("{hash}.compute.hlsl"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n")
}

/// Where `what` stands in `text`, once.
fn at(text: &str, what: &str) -> usize {
    assert_eq!(text.matches(what).count(), 1, "{what}");
    text.find(what).expect("counted")
}

#[test]
fn the_lanes_of_a_lamps_tile_meet_before_they_read() {
    // Each file with the reads that need what other lanes wrote: a meeting stands between the read and what is before it.
    for (set, hash, reads) in [
        ("replace", "559d9f0184e15fe3", &["uint _5692 = _67[0u];"][..]),
        ("replace-nort", "559d9f0184e15fe3", &["uint _5692 = _67[0u];"]),
        ("replace", "0e64f14fae060d04", &["uint _19228 = _91[_19208];", "uint _19240 = _91[_19213];", "bool _19595 = 255u < _91[_19578];"]),
        ("replace", "96ccb14ef981fd85", &["uint _22285 = _92[_22263];", "uint _22295 = _92[_22268];"]),
    ] {
        let code = text(set, hash);
        let mut from = 0;
        for read in reads {
            let read_at = at(&code, read);
            assert!(code[from..read_at].contains("GroupMemoryBarrierWithGroupSync();"), "{set}/{hash}: {read}");
            from = read_at;
        }
    }
    for hash in ["0e64f14fae060d04", "96ccb14ef981fd85"] {
        assert_eq!(text("replace", hash).matches(MEET).count(), 6, "{hash}");
    }
}

#[test]
fn a_lamps_tile_takes_its_place_as_a_waves_value() {
    for (hash, shared) in [("002e93a6cc2aa355", "_79[512u]"), ("dbdbf36298727135", "_77[512u]")] {
        let code = text("replace", hash);
        assert!(!code.contains(shared), "{hash}: the place still goes through group-shared memory");
        let told = at(&code, "lamp_place = WaveActiveMax(lamp_place);");
        assert!(at(&code, "uint lamp_place = 0u;") < told && told < at(&code, "255u < lamp_place"), "{hash}");
    }
}

/// A lane stores the depth of its two pixels whole, so no store leaves half of the last tile's behind.
#[test]
fn a_lane_of_the_checkerboard_trace_stores_its_two_depths_at_once() {
    let code = text("replace", "559d9f0184e15fe3");
    let whole = "_67[_5097 >> 2u] = (traced_depth << ((_5097 & 3u) << 3u)) | (traced_lit << (((_5097 & 3u) ^ 2u) << 3u));";
    let store = at(&code, whole);
    assert!(at(&code, "uint traced_depth = 0x7C00u;") < store && store < at(&code, "uint _5692 = _67[0u];"));
    assert!(!code.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("InterlockedAnd(_67")));
}

/// The lamps' trace sends four rays for the console's one; the pixel it fills takes all four of its neighbours' shares of
/// light, each from beside the depth it is judged by.
#[test]
fn the_filled_pixel_takes_its_neighbours_shares() {
    let code = text("replace", "559d9f0184e15fe3");
    assert!(at(&code, "#define LAMP_RAYS 4") < at(&code, "lamp_ray < lamp_rays"));
    for depth in ["_5856", "_5867", "_5875", "_5888"] {
        let judged = at(&code, &format!("_67[{depth} >> 2u]"));
        assert!(judged < at(&code, &format!("lamp_share({depth})")), "{depth}");
    }
    // As many rays as there can be, taken for a depth, are farther from any surface than the fill's bound.
    let as_depth = 4.0 * 2f32.powi(-24);
    assert!((1.0 - 0.01 / as_depth).abs() > 0.025);
}
