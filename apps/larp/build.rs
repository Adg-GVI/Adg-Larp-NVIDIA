//! Exports the two data symbols the D3D12 loader reads to pick the Agility
//! SDK's runtime (`src/agility.rs`), and compiles the replacement shaders.
//!
//! The replacement shaders (`shaders/replace/`, its `README.md`) are loaded
//! by the layer from `target/shader-replace/`, compiled. They are compiled
//! here so that no build of the program leaves them out or behind their
//! sources: each `<16 hex>.<stage>.hlsl` into `<16 hex>.<stage>.dxil` when
//! that is missing or older than the source or than any include (`*.hlsli`,
//! `*.h` under `shaders/`); and a `.views`, `.interface` or `.inputs` (C3NORT) file beside a
//! source is copied beside the output, and taken out of it once its source is gone; a source whose `.inputs` file has a `counts` line is
//! compiled with `LARP_COUNTS` defined (and again when that file changes). A file that fails, or is misnamed,
//! fails the build.
//!
//! The compiler is dxc: the one `DXC` names, else on a Windows host the
//! newest of the Windows Kits, else `dxc` on the path. Flags: `-O3` (dxc's
//! default, stated); validation on, which also writes the container's hash
//! (native D3D12 refuses a container without one outside developer mode);
//! `-Qstrip_reflect` drops the reflection part, which no runtime reads.
//!
//! The script runs again when anything under `shaders/` changes, and when
//! the output folder does: a compiled file taken out of it (to see a fault
//! go with a replacement) is put back by the next build. A build that
//! wrote into that folder is therefore followed by one more run of the
//! script, which writes nothing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
    }
    // C3NORT: and the set without ray tracing (`shaders/replace-nort`).
    for (set, folder, slice) in [
        ("replace", "shader-replace", "replacements.rs"),
        ("replace-nort", "shader-replace-nort", "replacements_nort.rs"),
    ] {
        replacements(set, folder);
        carried(set, folder, slice);
    }
}

/// The checkout that is built, as cargo names it now. (`env!` is where this script was compiled: a play
/// build after a worktree's into the same folder ran the worktree's script, and carried no replacement
/// once the worktree was gone.)
fn repo() -> PathBuf {
    PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo")).join("..").join("..")
}

/// (ours, C3RELEASE) `$OUT_DIR/<slice>`: the compiled replacements of
/// `target/<folder>` whose source is in `shaders/<set>`, as a slice of
/// (file name, `include_bytes!`) that `src/play.rs` carries and unpacks for a
/// play started from the release package.
fn carried(set: &str, folder: &str, slice: &str) {
    let repo = repo();
    let sources = repo.join("shaders").join(set);
    let out = repo.join("target").join(folder);
    let mut names: Vec<String> = std::fs::read_dir(&sources)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let (name, kind) = (path.file_stem()?.to_str()?.to_owned(), path.extension()?.to_str()?.to_owned());
            profile(&name)?;
            match kind.as_str() {
                "hlsl" => Some(format!("{name}.dxil")),
                "views" | "interface" | "inputs" => Some(format!("{name}.{kind}")),
                _ => None,
            }
        })
        .collect();
    names.sort();
    let mut text = String::from("&[\n");
    for name in &names {
        let file = out.join(name);
        assert!(file.is_file(), "{} was not made", file.display());
        text.push_str(&format!("    ({name:?}, include_bytes!({:?})),\n", file.display().to_string()));
    }
    text.push_str("]\n");
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join(slice);
    std::fs::write(&dest, text).unwrap_or_else(|e| panic!("{}: {e}", dest.display()));
}

/// A replacement's stage names and dxc's target profiles.
const STAGES: [(&str, &str); 4] = [("compute", "cs_6_6"), ("pixel", "ps_6_6"), ("vertex", "vs_6_6"), ("mesh", "ms_6_6")];

/// The target profile of a file named `<16 hex>.<stage>` (without its
/// extension); `None` for any other name.
fn profile(name: &str) -> Option<&'static str> {
    let (hash, stage) = name.split_once('.')?;
    if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    STAGES.iter().find(|(s, _)| *s == stage).map(|(_, p)| *p)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The newest include under `dir`, by modification time.
fn newest_include(dir: &Path, newest: &mut Option<SystemTime>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            newest_include(&path, newest);
        } else if matches!(path.extension().and_then(|e| e.to_str()), Some("hlsli" | "h")) {
            *newest = (*newest).max(modified(&path));
        }
    }
}

fn dxc() -> PathBuf {
    if let Some(named) = std::env::var_os("DXC").filter(|d| !d.is_empty()) {
        return named.into();
    }
    #[cfg(windows)]
    {
        let kits = Path::new(&std::env::var_os("ProgramFiles(x86)").unwrap_or_default()).join(r"Windows Kits\10\bin");
        let mut found: Vec<PathBuf> = std::fs::read_dir(kits)
            .into_iter()
            .flatten()
            .flatten()
            .map(|version| version.path().join("x64").join("dxc.exe"))
            .filter(|exe| exe.is_file())
            .collect();
        found.sort();
        if let Some(newest) = found.pop() {
            return newest;
        }
    }
    "dxc".into()
}

/// One file compiled; written beside the output and renamed, so a reader
/// never sees half a file, and on failure the old output stays.
fn compile(dxc: &Path, from: &Path, to: &Path, profile: &str, defines: &[&str]) -> Result<(), String> {
    let part = to.with_extension("dxil.part");
    let run = Command::new(dxc)
        .args(["-nologo", "-T", profile, "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect"])
        .args(defines.iter().flat_map(|d| ["-D", d]))
        .arg(from)
        .arg("-Fo")
        .arg(&part)
        .output()
        .map_err(|e| format!("dxc ({}) did not start: {e}; name the compiler in DXC", dxc.display()))?;
    if !run.status.success() {
        return Err(format!("{}:\n{}", from.display(), String::from_utf8_lossy(&run.stderr)));
    }
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))
}

/// C3NORT: whether an `.inputs` file has a `counts` line (the layer reads the rest).
fn counts(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| {
        text.lines().any(|l| l.split('#').next().unwrap_or_default().split_whitespace().next() == Some("counts"))
    })
}

fn replacements(set: &str, folder: &str) {
    let repo = repo();
    let shaders = repo.join("shaders");
    let sources = shaders.join(set);
    let out = repo.join("target").join(folder);
    println!("cargo:rerun-if-changed={}", shaders.display());
    println!("cargo:rerun-if-changed={}", out.display());
    println!("cargo:rerun-if-env-changed=DXC");
    let entries = std::fs::read_dir(&sources).unwrap_or_else(|e| panic!("{}: {e}", sources.display()));
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    // C3NORT r97: a copied `.views`, `.interface` or `.inputs` whose source is gone while its program's `.hlsl` stays is
    // taken out: an old `.inputs` would still declare its counters' bytes, another file's by now (0873f80dd84a3c5c's).
    for made in std::fs::read_dir(&out).into_iter().flatten().flatten().map(|e| e.path()) {
        if matches!(made.extension().and_then(|e| e.to_str()), Some("views" | "interface" | "inputs"))
            && let Some(source) = made.file_name().map(|n| sources.join(n))
            && !source.exists()
            && source.with_extension("hlsl").exists()
        {
            std::fs::remove_file(&made).unwrap_or_else(|e| panic!("{}: {e}", made.display()));
        }
    }
    let mut include = None;
    newest_include(&shaders, &mut include);
    let mut compiler: Option<PathBuf> = None;
    let mut failed: Vec<String> = Vec::new();
    for path in &files {
        let (Some(name), Some(kind)) =
            (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str()))
        else {
            continue;
        };
        if !matches!(kind, "hlsl" | "views" | "interface" | "inputs") {
            continue;
        }
        let Some(profile) = profile(name) else {
            failed.push(format!("{}: not named <16 hex digits>.<compute|pixel|vertex|mesh>.{kind}", path.display()));
            continue;
        };
        let from = modified(path);
        if kind != "hlsl" {
            let to = out.join(format!("{name}.{kind}"));
            if modified(&to) < from
                && let Err(e) = std::fs::copy(path, &to)
            {
                failed.push(format!("{}: {e}", to.display()));
            }
            continue;
        }
        // C3NORT: a source whose `.inputs` file has a `counts` line is compiled with
        // `LARP_COUNTS` defined (docs/topics/ray-tracing-off.md "Counters"), and again when that
        // file changes.
        let declarations = path.with_extension("inputs");
        let defines: &[&str] = if counts(&declarations) { &["LARP_COUNTS"] } else { &[] };
        let to = out.join(format!("{name}.dxil"));
        if modified(&to).is_some_and(|made| {
            Some(made) >= from && Some(made) >= include && Some(made) >= modified(&declarations)
        }) {
            continue;
        }
        if let Err(e) = compile(compiler.get_or_insert_with(dxc), path, &to, profile, defines) {
            failed.push(e);
        }
    }
    assert!(failed.is_empty(), "replacement shaders:\n{}", failed.join("\n"));
}
