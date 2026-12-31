//! Exports the two data symbols the D3D12 loader reads to pick the Agility
//! SDK's runtime (`src/agility.rs`), and compiles the replacement shaders.
//!
//! The replacement shaders (`shaders/replace/`, its `README.md`) are loaded
//! by the layer from `target/shader-replace/`, compiled. They are compiled
//! here so that no build of the program leaves them out or behind their
//! sources: each `<16 hex>.<stage>.hlsl` into `<16 hex>.<stage>.dxil` when
//! that is missing or older than the source or one of its quoted includes.
//! Missing or unrecognized dependencies force a compile. A `.views`, `.interface` or `.inputs` (C3NORT) file beside a
//! source is copied beside the output, and taken out of it once its source is gone; a source whose `.inputs` file has a `counts` line is
//! compiled with `LARP_COUNTS` defined (and again when that file changes). A file that fails, or is misnamed,
//! fails the build. A line of an `.inputs` file that begins with `dev` (C3HUNT) is a dev build's alone: [`dev_flavour`].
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
    let mut stamps = Stamps::new();
    for (set, folder, slice) in [
        ("replace", "shader-replace", "replacements.rs"),
        ("replace-nort", "shader-replace-nort", "replacements_nort.rs"),
    ] {
        replacements(set, folder, &mut stamps);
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
                "inputs" => given(&read(&path), false).map(|_| format!("{name}.{kind}")),
                "views" | "interface" => Some(format!("{name}.{kind}")),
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

/// C3HUNT. Only direct, quoted paths relative to the file containing the
/// directive. Follow both sides of conditionals, without interpreting macros.
/// Any other spelling, line splicing or unknown directive defers to DXC.
pub(crate) fn includes(text: &str) -> Option<Vec<&str>> {
    let mut paths = Vec::new();
    // The generated shader bodies are large. Visit only directive lines
    // unless a possible splice or alternate directive marker needs checking.
    if text.contains('\0') || text.contains("??")
        || ((text.contains('\\') || text.contains("%:")) && text.lines().any(|line| {
            line.trim_end().ends_with('\\')
                || (line.contains("%:") && (!line.trim_start().starts_with("//") || line.contains("*/")))
        }))
    {
        return None;
    }
    for (at, _) in text.match_indices('#') {
        let before = text[..at].rsplit('\n').next()?;
        if !before.contains('\r') && ((before.trim_start().starts_with("//") && !before.contains("*/"))
            || before.trim_start().starts_with("#define "))
        {
            continue;
        }
        if !before.trim().is_empty() {
            return None;
        }
        let after = text[at + 1..].lines().next()?.trim_start();
        let name = after.split(|c: char| !c.is_ascii_alphabetic()).next()?;
        match name {
            "include" => {
                let (path, tail) = after[name.len()..].trim_start().strip_prefix('"')?.split_once('"')?;
                let relative = path.strip_prefix("../").unwrap_or(path);
                if (!tail.trim().is_empty() && !tail.trim_start().starts_with("//"))
                    || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
                    || relative.split('/').any(|p| matches!(p, "" | "." | ".."))
                    || (relative != path && !relative.contains('/'))
                    || !matches!(Path::new(path).extension()?.to_str()?, "hlsl" | "hlsli" | "h")
                {
                    return None;
                }
                paths.push(path);
            }
            "if" | "ifdef" | "ifndef" | "elif" | "else" | "endif" | "define" | "undef" | "error" => {}
            _ => return None,
        }
    }
    Some(paths)
}

/// Each file's transitive maximum, shared by both sets and their dev variants
/// for this invocation only. A missing file cannot hide behind an older
/// directory timestamp. Inserting None first also makes a cycle fail closed.
pub(crate) type Stamps = std::collections::HashMap<PathBuf, Option<SystemTime>>;

pub(crate) fn newest(path: &Path, stamps: &mut Stamps, depth: usize) -> Option<SystemTime> {
    if let Some(&known) = stamps.get(path) {
        return known;
    }
    stamps.insert(path.to_owned(), None);
    if depth >= 16 {
        return None;
    }
    let mut time = modified(path)?;
    let text = std::fs::read_to_string(path).ok()?;
    for name in includes(&text)? {
        let parent = path.parent()?;
        let child = match name.strip_prefix("../") {
            Some(relative) => parent.parent()?.join(relative),
            None => parent.join(name),
        };
        time = time.max(newest(&child, stamps, depth + 1)?);
    }
    stamps.insert(path.to_owned(), Some(time));
    Some(time)
}

// The old declaration is also the evidence of a removed counts define.
pub(crate) fn inputs_current(made: SystemTime, declared: Option<SystemTime>, counted: bool, old: &str) -> bool {
    declared.is_none_or(|t| t <= made) && counted == counts(old)
}

fn current(path: &Path, to: &Path, stamps: &mut Stamps, counted: bool) -> bool {
    let Some(made) = modified(to) else { return false };
    if !inputs_current(made, modified(&path.with_extension("inputs")), counted, &read(&to.with_extension("inputs"))) {
        return false;
    }
    newest(path, stamps, 0).is_some_and(|stamp| stamp <= made)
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

/// A declaration's text, nothing without one.
fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The first word of a declaration's line; none of a comment or an empty line.
fn first(line: &str) -> Option<&str> {
    line.split('#').next().unwrap_or_default().split_whitespace().next()
}

/// C3NORT: whether an `.inputs` file's text has a `counts` line (the layer reads the rest).
fn counts(text: &str) -> bool {
    text.lines().any(|l| first(l) == Some("counts"))
}

/// C3HUNT: whether it has a line for a dev build alone.
fn for_dev(text: &str) -> bool {
    text.lines().any(|l| first(l) == Some("dev"))
}

/// C3HUNT: an `.inputs` file as a build has it: a dev build its `dev` lines without that word, any other all but those;
/// `None` where that declares nothing.
fn given(text: &str, dev: bool) -> Option<String> {
    let lines: Vec<&str> = text
        .lines()
        .filter_map(|l| match first(l) {
            Some("dev") => dev.then(|| l.trim_start()["dev".len()..].trim_start()),
            _ => Some(l),
        })
        .collect();
    lines.iter().any(|l| first(l).is_some()).then(|| lines.join("\n") + "\n")
}

/// C3HUNT: what a dev build (`probes/Build.ps1 -Dev`) runs in place of the files of the same names: in `target/<folder>-dev`,
/// where the layer of such a build alone looks (`shader_replace::with_dev`), each program whose `.inputs` file has `dev` lines,
/// compiled with `LARP_DEV_COUNTS` besides, and that file as it has it. A folder of its own, so that neither kind of build
/// makes the other's files anew, nor a release carries what only a dev build counts.
fn dev_flavour(sources: &[PathBuf], out: &Path, stamps: &mut Stamps, compiler: &mut Option<PathBuf>, failed: &mut Vec<String>) {
    let mut wanted: Vec<PathBuf> = Vec::new();
    for path in sources.iter().filter(|p| p.extension().is_some_and(|e| e == "hlsl")) {
        let declarations = path.with_extension("inputs");
        let text = read(&declarations);
        let Some((name, profile)) = path.file_stem().and_then(|s| s.to_str()).and_then(|n| Some((n, profile(n)?))) else {
            continue;
        };
        let Some(text) = for_dev(&text).then(|| given(&text, true)).flatten() else {
            continue;
        };
        let (inputs, to) = (out.join(format!("{name}.inputs")), out.join(format!("{name}.dxil")));
        std::fs::create_dir_all(out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
        if !current(path, &to, stamps, counts(&text)) {
            let defines: &[&str] = if counts(&text) { &["LARP_COUNTS", "LARP_DEV_COUNTS"] } else { &["LARP_DEV_COUNTS"] };
            if let Err(e) = compile(compiler.get_or_insert_with(dxc), path, &to, profile, defines) {
                failed.push(e);
                wanted.extend([inputs, to]);
                continue;
            }
        }
        if read(&inputs) != text
            && let Err(e) = std::fs::write(&inputs, &text)
        {
            failed.push(format!("{}: {e}", inputs.display()));
        }
        wanted.extend([inputs, to]);
    }
    for made in std::fs::read_dir(out).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| !wanted.contains(p)) {
        std::fs::remove_file(&made).unwrap_or_else(|e| panic!("{}: {e}", made.display()));
    }
    // (A folder that is not there would have the script run at every build.)
    if out.exists() {
        println!("cargo:rerun-if-changed={}", out.display());
    }
}

fn replacements(set: &str, folder: &str, stamps: &mut Stamps) {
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
            // Sorted after .hlsl. Keep prior flags alongside failed outputs.
            if kind == "inputs" && !failed.is_empty() {
                continue;
            }
            let to = out.join(format!("{name}.{kind}"));
            // C3HUNT: without what is a dev build's alone.
            let made = match (kind == "inputs").then(|| read(path)).filter(|text| for_dev(text)) {
                Some(text) => match given(&text, false) {
                    Some(text) if read(&to) != text => std::fs::write(&to, text),
                    None if to.exists() => std::fs::remove_file(&to),
                    _ => Ok(()),
                },
                None if modified(&to) < from || (kind == "inputs" && read(path) != read(&to)) => std::fs::copy(path, &to).map(drop),
                None => Ok(()),
            };
            if let Err(e) = made {
                failed.push(format!("{}: {e}", to.display()));
            }
            continue;
        }
        // C3NORT: a source whose `.inputs` file has a `counts` line is compiled with
        // `LARP_COUNTS` defined (docs/topics/ray-tracing-off.md "Counters"), and again when that
        // file changes.
        let declarations = path.with_extension("inputs");
        let defines: &[&str] = if counts(&read(&declarations)) { &["LARP_COUNTS"] } else { &[] };
        let to = out.join(format!("{name}.dxil"));
        if current(path, &to, stamps, !defines.is_empty()) {
            continue;
        }
        if let Err(e) = compile(compiler.get_or_insert_with(dxc), path, &to, profile, defines) {
            failed.push(e);
        }
    }
    if std::env::var_os("CARGO_FEATURE_DEV").is_some() {
        dev_flavour(&files, &out.with_file_name(format!("{folder}-dev")), stamps, &mut compiler, &mut failed);
    }
    assert!(failed.is_empty(), "replacement shaders:\n{}", failed.join("\n"));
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
}
