//! Builds the Z-ROX trainer (`Addons/zrox/game/mods/trainer`) for the title, for `lib.rs` to carry.
//!
//! The trainer is a freestanding x86-64 Windows DLL: `no_std`, no entry point, no default
//! libraries, no imports. Its own `.cargo/config.toml` sets the target and those link flags, so it
//! is a cargo build of its own, run from its folder into `OUT_DIR`, always in its release profile.
//! Nothing of the outer build's flags goes in (RUSTFLAGS would replace its link flags; a PGO or
//! clippy run is not for it).
//!
//! When it cannot be built (no `menu.gfx`, no network for its one dependency the first time, an
//! error), VIctory builds without the menu and a warning says why. `VICTORY_ZROX_DLL=<path>` takes
//! a trainer built elsewhere instead; `VICTORY_ZROX_BUILD=0` builds none.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(zrox_trainer)");
    println!("cargo::rerun-if-env-changed=VICTORY_ZROX_DLL");
    println!("cargo::rerun-if-env-changed=VICTORY_ZROX_BUILD");
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let zrox = manifest.join("game");
    let dll = match std::env::var_os("VICTORY_ZROX_DLL") {
        Some(path) => {
            // Not for our own build's output: written while this script runs,
            // it would look changed at every build.
            println!("cargo::rerun-if-changed={}", Path::new(&path).display());
            Some(PathBuf::from(path))
        }
        None if std::env::var_os("VICTORY_ZROX_BUILD").is_some_and(|v| v == "0") => {
            warn("VICTORY_ZROX_BUILD=0: built without the Z-ROX mod menu");
            None
        }
        None => build_trainer(&zrox),
    };
    let Some(dll) = dll else { return };
    match dll.canonicalize() {
        Ok(path) if path.is_file() => {
            println!("cargo::rustc-cfg=zrox_trainer");
            println!("cargo::rustc-env=ZROX_TRAINER_PATH={}", path.display());
        }
        _ => warn(&format!(
            "no trainer at {}: built without the Z-ROX mod menu",
            dll.display()
        )),
    }
}

fn warn(text: &str) {
    for line in text.lines() {
        println!("cargo::warning={line}");
    }
}

/// Builds the trainer into `OUT_DIR`; its DLL, or `None` after a warning.
fn build_trainer(zrox: &Path) -> Option<PathBuf> {
    // Everything the trainer is built from (directories are watched as a whole).
    for part in [
        "Cargo.toml",
        "crates/zrox-layout",
        "crates/zrox-rt",
        "crates/zrox/Cargo.toml",
        "crates/zrox/src",
        "crates/zrox/menu",
        "mods/trainer/Cargo.toml",
        "mods/trainer/Cargo.lock",
        "mods/trainer/.cargo",
        "mods/trainer/src",
    ] {
        println!("cargo::rerun-if-changed={}", zrox.join(part).display());
    }
    // The benchmark's list of places, which its Teleport page takes in.
    println!("cargo::rerun-if-changed={}", zrox.join("../../benchmark/src/spots.rs").display());
    // C3LIVE: what a program on this PC has it do, in a dev build alone, and the page it shares with the host for that.
    let live = std::env::var_os("CARGO_FEATURE_LIVE").is_some();
    if live {
        println!("cargo::rerun-if-changed={}", zrox.join("../../live/src/page.rs").display());
    }
    let movie = zrox.join("crates/zrox/menu/menu.gfx");
    if !movie.is_file() {
        warn(&format!(
            "built without the Z-ROX mod menu: {} is missing. It is the menu's compiled movie, in \
             the repository (Addons/zrox/game/crates/zrox/menu/README.md says where it comes from)",
            movie.display()
        ));
        return None;
    }
    let trainer = zrox.join("mods/trainer");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo")).join("trainer");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    // From the trainer's folder: cargo takes `.cargo/config.toml` from where it runs.
    cmd.current_dir(&trainer)
        .args(["build", "--release", "--locked", "--target-dir"])
        .arg(&out);
    if live {
        cmd.args(["--features", "live"]);
    }
    for (key, _) in std::env::vars_os() {
        let key = key.to_string_lossy();
        let outer = matches!(
            key.as_ref(),
            "RUSTFLAGS"
                | "CARGO_ENCODED_RUSTFLAGS"
                | "RUSTDOCFLAGS"
                | "CARGO_ENCODED_RUSTDOCFLAGS"
                | "RUSTC_WORKSPACE_WRAPPER"
                | "CLIPPY_ARGS"
                | "CARGO_TARGET_DIR"
        ) || key.starts_with("CARGO_BUILD_")
            || key.starts_with("CARGO_PROFILE_")
            || key.starts_with("CARGO_TARGET_");
        if outer {
            cmd.env_remove(key.as_ref());
        }
    }
    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) => {
            warn(&format!(
                "built without the Z-ROX mod menu: cannot run cargo for the trainer: {e}"
            ));
            return None;
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(20).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        warn(&format!(
            "built without the Z-ROX mod menu: the trainer's build ({}) failed:\n{}",
            trainer.display(),
            tail.join("\n")
        ));
        return None;
    }
    Some(out.join("x86_64-pc-windows-msvc/release/zrox_trainer.dll"))
}
