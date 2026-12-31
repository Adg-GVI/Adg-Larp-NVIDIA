//! C3HUNT. Exercise the build script's own decisions without invoking DXC.
#[allow(dead_code)]
#[path = "../build.rs"]
mod script;

use script::{Stamps, includes, inputs_current, newest};
use std::path::Path;
use std::time::{Duration, SystemTime};

#[test]
fn shader_deps_quoted_paths_follow_both_arms() {
    let text = "// #include MACRO\n#if X\n# include \"a.h\" // note\n#else\n#include \"../replace/b.hlsli\"\n#endif";
    assert_eq!(includes(text), Some(vec!["a.h", "../replace/b.hlsli"]));
    assert_eq!(includes("float f;"), Some(Vec::new()));
    assert_eq!(includes("#define CB4(off) asfloat(cb.Load(off##u))"), Some(Vec::new()));
}

#[test]
fn shader_deps_unknown_forms_and_absent_files_are_not_fresh() {
    for form in [
        "#include HEADER",
        "#include <a.h>",
        "#include \"a.h\" extra",
        "#include \"../outside.h\"",
        "#include \"../../other/file.h\"",
        "#/**/include \"a.h\"",
        "#inc\\\nlude \"a.h\"",
        "#include_next \"a.h\"",
        "%:include \"a.h\"",
    ] {
        assert!(includes(form).is_none(), "{form}");
    }
    let absent = Path::new(env!("CARGO_MANIFEST_DIR")).join("missing-shader-dependency.h");
    assert_eq!(newest(&absent, &mut Stamps::new(), 0), None);
    assert_eq!(newest(Path::new(file!()), &mut Stamps::new(), 16), None);
}

#[test]
fn shader_deps_roomcells_direct_nested_and_independent() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders");
    let future = SystemTime::UNIX_EPOCH + Duration::from_secs(8_000_000_000);
    for (source, changed, affected) in [
        ("replace-nort/b48d48f8304e5bd3.compute.hlsl", "replace-nort/roomcells.hlsli", true),
        ("replace-nort/6a62009bc6a4146e.compute.hlsl", "replace-nort/roomcells.hlsli", true),
        ("replace/a41f0b553a07e79d.compute.hlsl", "replace-nort/roomcells.hlsli", false),
        ("replace/a41f0b553a07e79d.compute.hlsl", "replace/813783478ebb80e6.compute.hlsl", true),
    ] {
        let mut stamps = Stamps::from([(root.join(changed), Some(future))]);
        let path = root.join(source);
        assert_eq!(newest(&path, &mut stamps, 0).unwrap() == future, affected, "{source}");
        let mut missing = Stamps::from([(root.join(changed), None)]);
        assert_eq!(newest(&path, &mut missing, 0).is_none(), affected, "{source}");
        let count = stamps.len();
        assert_eq!(newest(&path, &mut stamps, 0).unwrap() == future, affected);
        assert_eq!(stamps.len(), count);
    }
}

#[test]
fn shader_deps_changed_added_and_removed_count_declarations() {
    let made = SystemTime::UNIX_EPOCH;
    let changed = made + Duration::from_secs(1);
    assert!(inputs_current(made, Some(made), true, "counts 128"));
    assert!(!inputs_current(made, Some(changed), true, "counts 128"));
    assert!(!inputs_current(made, None, false, "counts 128"));
    assert!(!inputs_current(made, Some(made), true, ""));
    assert!(inputs_current(made, None, false, ""));
}
