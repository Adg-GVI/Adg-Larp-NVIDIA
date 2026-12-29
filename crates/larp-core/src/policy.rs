//! Rule #1, enforced at runtime: game-derived data never lands in the repo.
//!
//! Everything larp produces from the user's files (converted assets,
//! prepared images, shader caches, crash dumps) is as much "from the game"
//! as the files themselves. Every tool that writes such output must call
//! [`ensure_outside_repo`] on the destination first.
//!
//! The one place inside a source tree that may hold it: the folders in
//! [`OUTPUT_FOLDERS`] at its root, which `.gitignore` keeps out of git and
//! the asset policy (`cargo xtask policy`) never sees (the user,
//! 2026-12-06: every cache, data and log of the project in its own folder;
//! docs/topics/asset-policy.md "Output folders").

use std::path::{Component, Path, PathBuf};

/// Marker file at the root of the source tree.
pub const ROOT_MARKER: &str = ".larp-root";

/// The source tree's own output folders (all in `.gitignore`): the play
/// cache, the play data, every log, and agents' work (builds per line,
/// experiment copies, scratch).
pub const OUTPUT_FOLDERS: &[&str] = &["Cache", "Data", "Logs", "Work"];

/// Is `path` (resolved) in one of `root`'s [`OUTPUT_FOLDERS`]?
fn in_output_folder(path: &Path, root: &Path) -> bool {
    path.strip_prefix(root).ok().and_then(|rest| rest.components().next()).is_some_and(|first| {
        let first = first.as_os_str().to_string_lossy();
        OUTPUT_FOLDERS.iter().any(|f| f.eq_ignore_ascii_case(&first))
    })
}

/// The source tree this binary was compiled from.
fn compiled_workspace_root() -> PathBuf {
    // crates/larp-core -> workspace root
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

#[derive(Debug, thiserror::Error)]
pub enum PolicyError {
    #[error(
        "refusing to use {path} for game-derived data: it is inside the larp source tree \
         ({root}). Keep game files, caches and outputs outside the repository"
    )]
    InsideRepo { path: PathBuf, root: PathBuf },
    #[error("cannot resolve {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// Returns `Ok` only if `path` is outside every larp source tree, or in
/// one of a tree's [`OUTPUT_FOLDERS`].
///
/// `path` does not have to exist yet. Two checks are made:
/// 1. it is not below the source tree this binary was built from;
/// 2. none of its ancestors contains the [`ROOT_MARKER`] file (catches
///    other clones/copies of the repository).
pub fn ensure_outside_repo(path: &Path) -> Result<(), PolicyError> {
    let resolved = resolve(path)?;

    if let Ok(root) = std::fs::canonicalize(compiled_workspace_root())
        && root.join(ROOT_MARKER).is_file()
        && resolved.starts_with(&root)
        && !in_output_folder(&resolved, &root)
    {
        return Err(PolicyError::InsideRepo {
            path: path.to_path_buf(),
            root,
        });
    }

    for ancestor in resolved.ancestors() {
        if ancestor.join(ROOT_MARKER).is_file() && !in_output_folder(&resolved, ancestor) {
            return Err(PolicyError::InsideRepo {
                path: path.to_path_buf(),
                root: ancestor.to_path_buf(),
            });
        }
    }
    Ok(())
}

/// Canonicalizes the longest existing prefix of `path` and re-appends the
/// rest, so that paths which do not exist yet can still be compared.
fn resolve(path: &Path) -> Result<PathBuf, PolicyError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|source| PolicyError::Io {
                path: path.to_path_buf(),
                source,
            })?
            .join(path)
    };

    let mut existing = absolute.as_path();
    let mut rest = Vec::new();
    loop {
        match std::fs::canonicalize(existing) {
            Ok(canon) => {
                let mut out = canon;
                for component in rest.iter().rev() {
                    out.push(component);
                }
                return Ok(normalize(&out));
            }
            Err(source) => match (existing.parent(), existing.file_name()) {
                (Some(parent), Some(name)) => {
                    rest.push(name.to_os_string());
                    existing = parent;
                }
                _ => {
                    return Err(PolicyError::Io {
                        path: path.to_path_buf(),
                        source,
                    });
                }
            },
        }
    }
}

/// Removes `.` and resolves `..` lexically (only used on the non-existing tail).
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_folders_inside_the_tree_are_allowed() {
        let tree = tempfile_dir("larp-policy-tree");
        std::fs::write(tree.join(ROOT_MARKER), "").unwrap();
        for f in OUTPUT_FOLDERS {
            ensure_outside_repo(&tree.join(f).join("pipelines")).unwrap();
        }
        assert!(ensure_outside_repo(&tree.join("crates").join("cache")).is_err());
        assert!(ensure_outside_repo(&tree.join("CacheX")).is_err());
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// A fresh folder of its own under the system's temp folder.
    fn tempfile_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
