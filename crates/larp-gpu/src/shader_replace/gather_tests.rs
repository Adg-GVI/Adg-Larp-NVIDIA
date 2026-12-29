//! C3LIGHT: the title's final gather by our text (`shaders/replace/final_gather.hlsli`; `docs/topics/bounced-light.md` "The
//! gather's draws"), as the build compiles it, with our switches and with the title's: it binds what the translations bind
//! and reads the entries of the title's tables that they read. That the title's switches give the translation's light is
//! seen in the game (`g.shader` against `off`, the world held): no test here runs a program of the title's.

use super::{inputs, load};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PLAIN: &str = "2dc364df5d3278b8";
const THIN: &str = "940c2635dc1312f4";
/// Every switch at the title's value.
const TITLE: &str = "#define GATHER_BLEND 0\n#define GATHER_TENT 0\n#define GATHER_KEEP 0\n#define GATHER_SHIFT 1\n";

fn set() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("shaders").join("replace")
}

fn text() -> String {
    std::fs::read_to_string(set().join("final_gather.hlsli")).expect("the text").replace('\r', "")
}

/// The entries (their bytes) of table `table` named in the text, those of the thin things' parts alone or the others'.
fn entries(text: &str, table: &str, thin: bool) -> BTreeSet<u32> {
    let (mut within, mut found) = (false, BTreeSet::new());
    for line in text.lines() {
        match line.trim() {
            "#if GATHER_THIN" => within = true,
            "#endif" => within = false,
            _ => {}
        }
        if within != thin {
            continue;
        }
        for named in line.split(&format!("({table}, ")).skip(1) {
            let named = named.split(')').next().unwrap_or_default();
            found.extend(named.split([' ', ',']).filter_map(|w| w.strip_suffix('u')?.parse::<u32>().ok()));
        }
    }
    found
}

#[test]
fn the_gather_compiles_and_binds_what_the_translation_binds() {
    let exe = std::env::current_exe().expect("the test's path");
    let dir = exe.parent().expect("its folder").join(format!("c3light-gather-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("made");
    for hash in [PLAIN, THIN] {
        for (which, switches) in [("ours", ""), ("the title's", TITLE)] {
            let (from, to) = (dir.join("gather.hlsl"), dir.join(format!("{hash}.compute.dxil")));
            std::fs::write(&from, format!("{switches}#include \"{hash}.compute.hlsl\"\n")).expect("written");
            let run = std::process::Command::new(super::tests::dxc_exe())
                .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect", "-I"])
                .arg(set())
                .arg(&from)
                .arg("-Fo")
                .arg(&to)
                .output()
                .expect("dxc runs");
            assert!(run.status.success(), "{hash}, {which}: {}", String::from_utf8_lossy(&run.stderr));
            let (_, file) = load(&to).unwrap_or_else(|e| panic!("{hash}, {which}: {e}"));
            // Kind (1 sampler, 2 constants, 4 raw view), space, register: samplers s0, s1; user data b0; the tables' words
            // and shifts.
            let bound: BTreeSet<_> = file.bindings.iter().flat_map(|b| (b.lower..=b.upper).map(|r| (b.kind, b.space, r))).collect();
            assert_eq!(bound, BTreeSet::from([(1, 0, 0), (1, 0, 1), (2, 0, 0), (4, 1, 252), (4, 1, 253)]), "{hash}, {which}");
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// The entries the two translations read. (Of table 0 the thin things' translation reads 384 too, for the materials 21, 22 and
/// 29, which let no light through: nothing of its light depends on it.)
#[test]
fn the_gather_reads_the_entries_the_translations_read() {
    let text = text();
    let both0 = [736, 896, 992, 1056, 1120, 1472, 1536, 1664, 1792, 1856, 2528, 2752, 2944, 3008, 3200, 3424, 3936];
    let both1 = [0, 32, 96, 160, 256, 320, 352, 384, 416, 448, 480, 512, 544, 576];
    assert_eq!(entries(&text, "tab0", false), BTreeSet::from(both0));
    assert_eq!(entries(&text, "tab1", false), BTreeSet::from(both1));
    assert_eq!(entries(&text, "tab0", true), BTreeSet::from([1632, 2240, 2496, 3040, 3616]));
    assert_eq!(entries(&text, "tab1", true), BTreeSet::from([128]));
    assert!(text.contains("[numthreads(8, 4, 1)]") && text.contains("gid.x + ud[1].z"), "the title's groups, from their first");
    for hash in [PLAIN, THIN] {
        let given = std::fs::read_to_string(set().join(format!("{hash}.compute.inputs"))).expect("the file");
        assert!(inputs(&given).expect("it reads").as_translation, "{hash}: its entries come as the translation's");
    }
}

#[test]
fn the_gather_s_switches_are_ours_unless_named() {
    let text = text();
    for (name, value) in [("BLEND", "1"), ("TENT", "1"), ("KEEP", "1"), ("SHIFT", "2"), ("REACH", "0.25f")] {
        assert!(text.contains(&format!("#ifndef GATHER_{name}\n#define GATHER_{name} {value}\n#endif")), "GATHER_{name} {value}");
    }
}
