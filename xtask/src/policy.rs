//! Rule #1, statically: the repository only ever contains small text files
//! that we wrote. See docs/topics/asset-policy.md.
//!
//! This is an allowlist, not a blocklist: a file passes only if its name is
//! on the list, it is not too big, it is text, and it does not smuggle data
//! inside text (long hex/base64 runs).

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

// (The translator's one file is 570 KiB of source.)
const MAX_FILE_SIZE: usize = 640 * 1024;
const MAX_ENCODED_RUN: usize = 512;

const ALLOWED_EXTENSIONS: &[&str] = &[
    "rs", "toml", "md", "txt", "lock", "yml", "yaml", "json", "hlsl", "hlsli", "ps1", "cmd", "sh",
    // The Z-ROX menu's sources (mods/zrox/crates/zrox/menu): Haxe and the movie's converter.
    "hx", "py",
];
const ALLOWED_NAMES: &[&str] = &[
    ".gitignore",
    ".gitattributes",
    ".editorconfig",
    ".larp-root",
    "pre-commit",
    "LICENSE",
    "LICENSE-MIT",
    "LICENSE-APACHE",
];

/// D3D12 Memory Allocator and NIS (C++, their licences beside them) and the replacement
/// shaders' interface and view files (text).
const EXTRA_EXTENSIONS: &[&str] = &["cpp", "h", "interface", "views", "inputs"];
/// The replacement shaders (`shaders/replace`, and CGBJ C3NORT's set without ray tracing,
/// `shaders/replace-nort`, whose prefix this is too): rewritten title programs, up to 3 MB each.
const SHADERS: &str = "shaders/replace";
const SHADER_MAX: usize = 4 * 1024 * 1024;

/// Paths explicitly exempted, with a reason. Keep this empty if at all possible.
const EXCEPTIONS: &[(&str, &str)] = &[
    (
        "crates/larp-formats/src/bcpack-tables.bin",
        "the BCPack format's constant tables: nothing decodes without them and they cannot be derived (owner's decision, 2026-11-23; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/crates/zrox/menu/menu.gfx",
        "the Z-ROX mod menu's movie (GPL, compiled by Z-ROX from its own Haxe sources, nothing of the game's): the trainer is built with it (owner's decision, 2026-11-30; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/crates/zrox/menu/DejaVuSans.ttf",
        "DejaVu Sans, the font the Z-ROX menu's movie embeds; needed to rebuild it (free licence beside it; owner's decision, 2026-11-30; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/crates/zrox/src/lang_tables.bin",
        "the Z-ROX menu's translation tables, made by Z-ROX's own lang tools from its texts; Z-ROX plus5 (GPL, KLVS and Z-ROX): the trainer is built with it as Z-ROX ships it (owner's decision, 2026-12-06: their whole tree in the repository with exceptions; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/mods/trainer/src/esp/esp.gfx",
        "the trainer's ESP overlay movie (642 bytes), compiled by Z-ROX; Z-ROX plus5 (GPL, KLVS and Z-ROX): the trainer is built with it as Z-ROX ships it (owner's decision, 2026-12-06: their whole tree in the repository with exceptions; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/mods/trainer/src/vignette.xml",
        "the trainer's vignette description (XML text); Z-ROX plus5 (GPL, KLVS and Z-ROX): the trainer is built with it as Z-ROX ships it (owner's decision, 2026-12-06: their whole tree in the repository with exceptions; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/mods/trainer/src/props_data.rs",
        "the trainer's prop tables (1.6 MB: prop names recovered from the levels archive index, with their hashes); Z-ROX plus5 (GPL, KLVS and Z-ROX): the trainer is built with it as Z-ROX ships it (owner's decision, 2026-12-06: their whole tree in the repository with exceptions; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/mods/trainer/src/appearance_data.rs",
        "the trainer's appearance tables (hashes of the game's wardrobe data); Z-ROX plus5 (GPL, KLVS and Z-ROX): the trainer is built with it as Z-ROX ships it (owner's decision, 2026-12-06: their whole tree in the repository with exceptions; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/mods/trainer/src/people_data.rs",
        "the trainer's people tables (hashes of the game's wardrobe data); Z-ROX plus5 (GPL, KLVS and Z-ROX): the trainer is built with it as Z-ROX ships it (owner's decision, 2026-12-06: their whole tree in the repository with exceptions; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/mods/trainer/src/wardrobe_data.rs",
        "the trainer's wardrobe tables (hashes of the game's wardrobe data); Z-ROX plus5 (GPL, KLVS and Z-ROX): the trainer is built with it as Z-ROX ships it (owner's decision, 2026-12-06: their whole tree in the repository with exceptions; docs/topics/asset-policy.md)",
    ),
    (
        "mods/zrox/crates/zrox/menu/DejaVuSans-Bold.ttf",
        "DejaVu Sans Bold, the font the Z-ROX menu's movie embeds; needed to rebuild it (free licence beside it; owner's decision, 2026-11-30; docs/topics/asset-policy.md)",
    ),
];

/// Signatures of formats that must never be committed.
const FORBIDDEN_MAGIC: &[(&[u8], &str)] = &[
    (b"MZ", "PE executable"),
    (b"DXBC", "shader container"),
    (b"DDS ", "DDS texture"),
    (b"RIFF", "RIFF (audio/video)"),
    (b"BC\xC0\xDE", "LLVM bitcode"),
    (b"Microsoft C/C++ MSF", "PDB"),
    (b"!<arch>", "library archive"),
    (b"PK\x03\x04", "zip"),
    (b"7z\xBC\xAF", "7-zip"),
    (b"MSCF", "cabinet"),
    (b"\xD0\xCF\x11\xE0", "MSI/OLE"),
];

pub fn run(root: &Path, staged: bool) -> Result<()> {
    let files = list_files(root, staged)?;
    let mut violations = Vec::new();
    for path in &files {
        if EXCEPTIONS.iter().any(|(p, _)| p == path) {
            continue;
        }
        let content = if staged {
            let out = Command::new("git")
                .args(["show", &format!(":{path}")])
                .current_dir(root)
                .output()?;
            if !out.status.success() {
                continue; // deleted in the index
            }
            out.stdout
        } else {
            match std::fs::read(root.join(path)) {
                Ok(c) => c,
                Err(_) => continue,
            }
        };
        for problem in check(path, &content) {
            violations.push(format!("{path}: {problem}"));
        }
    }
    if violations.is_empty() {
        println!("asset policy: {} files ok", files.len());
        return Ok(());
    }
    for v in &violations {
        eprintln!("POLICY: {v}");
    }
    bail!(
        "{} asset-policy violation(s). Nothing from the game may be committed; \
         see docs/topics/asset-policy.md",
        violations.len()
    )
}

fn list_files(root: &Path, staged: bool) -> Result<Vec<String>> {
    let git = |args: &[&str]| -> Result<Option<Vec<String>>> {
        let out = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .context("running git")?;
        if !out.status.success() {
            return Ok(None);
        }
        Ok(Some(
            out.stdout
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).replace('\\', "/"))
                .collect(),
        ))
    };
    if staged {
        return git(&[
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
        ])?
        .context("--staged needs a git repository");
    }
    if let Some(mut tracked) = git(&[
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ])? {
        tracked.sort();
        tracked.dedup();
        return Ok(tracked);
    }
    // Not a git repository: walk everything except build output.
    Ok(walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some("target" | ".git")))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            e.path()
                .strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .collect())
}

/// All problems with one file. Pure, for testing.
pub fn check(path: &str, content: &[u8]) -> Vec<String> {
    let mut problems = Vec::new();
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    let allowed = ALLOWED_NAMES.contains(&name)
        || ext
            .as_deref()
            .is_some_and(|e| ALLOWED_EXTENSIONS.contains(&e) || EXTRA_EXTENSIONS.contains(&e));
    if !allowed {
        problems.push("file type not on the allowlist".to_owned());
    }
    let max = if path.starts_with(SHADERS) { SHADER_MAX } else { MAX_FILE_SIZE };
    if content.len() > max {
        problems.push(format!("{} bytes exceeds the {max}-byte limit", content.len()));
    }
    for (magic, what) in FORBIDDEN_MAGIC {
        if content.starts_with(magic) {
            problems.push(format!("looks like a {what}"));
        }
    }
    if content.contains(&0) {
        problems.push("binary content (NUL bytes)".to_owned());
    } else if let Some(run) = longest_encoded_run(content)
        && run > MAX_ENCODED_RUN
    {
        problems.push(format!("{run}-character hex/base64 run (embedded data?)"));
    } else {
        let digits = longest_hex_literal_run(content);
        if digits > MAX_ENCODED_RUN {
            problems.push(format!(
                "{digits} hex digits in one run of \\x/0x literals (embedded data?)"
            ));
        }
    }
    problems
}

/// Longest run of characters that could be hex or base64 payload.
fn longest_encoded_run(content: &[u8]) -> Option<usize> {
    let is_payload = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=');
    content.split(|b| !is_payload(b)).map(<[u8]>::len).max()
}

/// Most hex digits in `\xNN` escapes or `0x` literals with only commas,
/// whitespace or backslashes between them: a byte string or `xxd -i` array,
/// which `longest_encoded_run` sees as many 3- or 4-character runs.
/// shortcut: decimal arrays (`[77, 90, ...]`) still pass, add a literal count if one shows up.
fn longest_hex_literal_run(content: &[u8]) -> usize {
    let (mut i, mut run, mut longest) = (0, 0, 0);
    while i < content.len() {
        match &content[i..] {
            [b'\\' | b'0', b'x' | b'X', rest @ ..] => {
                let len = rest
                    .iter()
                    .take_while(|b| b.is_ascii_hexdigit() || **b == b'_')
                    .count();
                run += rest[..len].iter().filter(|b| b.is_ascii_hexdigit()).count();
                longest = longest.max(run);
                // Skip a type suffix such as `u8` or `u32`.
                let suffix = rest[len..]
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric())
                    .count();
                i += 2 + len + suffix;
            }
            [b, ..] if matches!(b, b',' | b'\\') || b.is_ascii_whitespace() => i += 1,
            _ => {
                run = 0;
                i += 1;
            }
        }
    }
    longest
}

#[cfg(test)]
mod tests {
    use super::check;

    /// Enforces the policy wherever tests run, even in clones without the hook.
    #[test]
    fn repository_passes_policy() {
        super::run(&crate::workspace_root(), false).unwrap();
    }

    #[test]
    fn accepts_source() {
        assert!(check("crates/x/src/lib.rs", b"fn main() {}\n").is_empty());
        assert!(check(".gitignore", b"/target/\n").is_empty());
        assert!(check(".githooks/pre-commit", b"#!/bin/sh\n").is_empty());
    }

    #[test]
    fn rejects_game_like_files() {
        assert!(!check("assets/tex.dds", b"DDS \x7c\0\0\0").is_empty());
        assert!(
            !check("notes.txt", b"MZ\x90\0").is_empty(),
            "magic wins over extension"
        );
        assert!(
            !check("data.bin", b"hello").is_empty(),
            "extension not allowed"
        );
        assert!(
            !check("a.rs", &vec![b'a'; 600 * 1024]).is_empty(),
            "too big"
        );
    }

    #[test]
    fn rejects_data_smuggled_into_text() {
        let blob = format!("const DATA: &str = \"{}\";", "A1".repeat(400));
        assert!(!check("src/blob.rs", blob.as_bytes()).is_empty());
    }

    /// Synthetic bytes, never game data.
    fn synthetic(n: u32) -> impl Iterator<Item = u32> {
        (0..n).map(|i| (i * 37 + 11) % 256)
    }

    #[test]
    fn rejects_data_smuggled_as_an_escaped_byte_string() {
        // 4096 bytes as one unbroken `\xNN` hex run, the shape a byte-string
        // literal of copied data takes.
        let esc: String = synthetic(4096).map(|b| format!("\\x{b:02x}")).collect();
        let src = format!("pub const DATA: &[u8] = b\"{esc}\";\n");
        assert!(
            !check("src/data.rs", src.as_bytes()).is_empty(),
            "{} bytes of \\x-escaped hex passed",
            src.len()
        );
    }

    #[test]
    fn rejects_data_smuggled_as_a_hex_byte_array() {
        // `xxd -i` style: 4096 bytes as hex literals.
        let lits: Vec<String> = synthetic(4096).map(|b| format!("0x{b:02x}")).collect();
        let src = format!("pub const DATA: [u8; 4096] = [{}];\n", lits.join(", "));
        assert!(
            !check("src/data.rs", src.as_bytes()).is_empty(),
            "{} bytes of hex array passed",
            src.len()
        );
        // A short constant table, like the 16-entry ones in the tree, stays legal.
        let table: Vec<String> = synthetic(16).map(|w| format!("0x{w:08x}_u32")).collect();
        let src = format!(
            "const T: [u32; 16] = [\n    {},\n];\n",
            table.join(",\n    ")
        );
        assert!(check("src/table.rs", src.as_bytes()).is_empty());
    }
}
